//! Setup/launch compatibility with the public recomplauncher.json format. Catalog
//! discovery remains Romora's responsibility; the installed release owns this recipe.
pub mod paths;
pub mod profile;
mod config;
mod inputs;
mod disc;
mod identity;
mod nup;
mod managed;
mod saves;
pub use saves::Saves;
pub use identity::{ids as disc_ids, serial as playstation_boot_code};

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use profile::{Choices, Input, Preparation, PrepareOption, Profile, Step};
use paths::Paths;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone)]
pub struct Command {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
    pub completion: Option<Completion>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    pub markers: Vec<(PathBuf, Option<MarkerStamp>)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkerStamp {
    pub size: u64,
    pub modified: Option<std::time::SystemTime>,
    pub digest: String,
}

impl MarkerStamp {
    pub fn read(path: &Path) -> Result<Option<Self>, String> {
        let meta = match std::fs::metadata(path) {
            Ok(meta) => meta,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        if !meta.is_file() { return Err(format!("Preparation output is not a file: {}", path.display())); }
        Ok(Some(Self { size: meta.len(), modified: meta.modified().ok(), digest: managed::hash(path)? }))
    }

    pub fn changed_from(&self, before: Option<&Self>, after: Option<&Self>) -> bool {
        match (before, after) {
            (None, Some(_)) => true,
            (Some(a), Some(b)) => a.size != b.size || a.modified != b.modified || a.digest != b.digest,
            _ => false,
        }
    }
}

pub trait Host {
    fn pick(&mut self, input: &Input) -> Result<Option<PathBuf>, String>;
    fn option(&mut self, option: &PrepareOption) -> Result<bool, String>;
    fn run(&mut self, command: &Command) -> Result<(), String>;
    fn gpu(&self) -> Option<&str> { None }
    fn progress(&mut self, _message: &str) {}
    fn game(&mut self, _games: &[profile::Subgame]) -> Result<usize, String> { Err("Choose which game in this release to set up".into()) }
}

/// Why a profile could not be loaded. Callers decide by the variant, never by the message.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// This folder's recomplauncher.json can't be used (unreadable, invalid, too big,
    /// outside its folder or for another repository); another location may still have one.
    #[error("{0}")]
    Unusable(String),
    /// The profile is valid but names another repository. Projects get moved and renamed, so
    /// a caller may still use it when no location has a profile for this repository.
    #[error("{0}")]
    ForeignRepo(String),
    /// The profile is fine but setting it up failed.
    #[error("{0}")]
    Failed(String),
}

impl From<String> for LoadError {
    fn from(e: String) -> Self { LoadError::Failed(e) }
}

impl From<LoadError> for String {
    fn from(e: LoadError) -> Self { e.to_string() }
}

pub struct Setup {
    pub profile: Profile,
    pub paths: Paths,
    choices: Choices,
    choice_file: PathBuf,
    release: String,
    selected_game: Option<String>,
}

impl Setup {
    /// User folders (`{config}`, `{local}`, ...) the port is told on its start or build command
    /// line live inside its own data folder, so everything it keeps stays in the Ports folder
    /// (Longshot: `--profile {config}/Longshot`). Folders only named for saves or settings are
    /// where the port writes by itself, so they stay the real ones. Call after the real
    /// folders are filled in.
    pub fn keep_told_folders_in_ports(&mut self) -> Result<(), String> {
        let mut args: Vec<&String> = Vec::new();
        if let Some(start) = &self.profile.start { args.extend(&start.args); }
        if let Some(prepare) = &self.profile.prepare { args.extend(&prepare.args); }
        for game in &self.profile.games { args.extend(&game.args); }
        let told: Vec<&str> = paths::USER_ROOTS.into_iter().filter(|root| args.iter().any(|a| a.contains(&format!("{{{root}}}")))).collect();
        for root in told {
            let inside = self.paths.path(&format!("{{data}}/user/{root}"))?;
            std::fs::create_dir_all(&inside).map_err(|e| format!("Could not make the port's {root} folder: {e}"))?;
            self.paths.values.insert(root.into(), paths::plain_os_path(&inside.to_string_lossy()));
            self.paths.portable.insert(root.into());
        }
        Ok(())
    }

    /// Let a user retry a preparation after declining a required license/option.
    pub fn retry_required_options(&mut self) {
        if let Some(prepare) = &self.profile.prepare {
            for option in prepare.options.iter().filter(|option| option.required) {
                if self.choices.options.get(&option.id) == Some(&false) { self.choices.options.remove(&option.id); }
            }
        }
    }

    /// Reset persisted picks for an explicit setup action, preserving installed files.
    pub fn reconfigure(&mut self) {
        self.choices.inputs.clear();
        self.choices.options.clear();
        self.choices.invalid.clear();
        self.choices.skipped.clear();
        self.choices.checked.clear();
        self.choices.verified_dumps.clear();
        self.choices.prepared_release = None;
        // None is reserved for a truly first-time install, where valid built-in
        // outputs may be accepted without running the preparation program.
        self.choices.prepared_inputs = Some("force-reconfigure".into());
        self.choices.prepared_game = None;
    }

    #[cfg(test)]
    pub fn load(install: &Path, game: &Path, repo: &str) -> Result<Option<Self>, String> {
        Self::load_from(install, install, game, repo).map_err(String::from)
    }

    /// Load a profile from one directory while using another directory as the
    /// executable and writable install root (used for unpacked AppImages).
    pub fn load_from(profile_root: &Path, install: &Path, game: &Path, repo: &str) -> Result<Option<Self>, LoadError> {
        Self::load_profile(profile_root, install, game, Some(repo))
    }

    /// Like `load_from`, but accepts a profile whatever repository it names.
    pub fn load_from_any_repo(profile_root: &Path, install: &Path, game: &Path) -> Result<Option<Self>, LoadError> {
        Self::load_profile(profile_root, install, game, None)
    }

    fn load_profile(profile_root: &Path, install: &Path, game: &Path, repo: Option<&str>) -> Result<Option<Self>, LoadError> {
        let path = profile_root.join("recomplauncher.json");
        let metadata = match std::fs::metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(LoadError::Unusable(format!("Could not read recomplauncher.json: {e}"))),
        };
        if !metadata.is_file() || metadata.len() > 1024 * 1024 { return Err(LoadError::Unusable("recomplauncher.json must be a file of at most 1 MiB".into())); }
        paths::confined(profile_root, &path).map_err(LoadError::Unusable)?;
        let text = std::fs::read_to_string(path).map_err(|e| LoadError::Unusable(format!("Could not read recomplauncher.json: {e}")))?;
        let mut profile: Profile = serde_json::from_str(&text).map_err(|e| LoadError::Unusable(format!("Invalid recomplauncher.json: {e}")))?;
        if profile.format != 1 { return Err(LoadError::Unusable(format!("Unsupported recomplauncher.json format {}", profile.format))); }
        if let (Some(named), Some(repo)) = (&profile.repo, repo) {
            if !same_repo(named, repo) { return Err(LoadError::ForeignRepo(format!("recomplauncher.json names the repository {named}, not {repo}"))); }
        }
        inputs::normalize(&mut profile)?;
        let mut paths = Paths::new(install, game)?;
        paths.input_ids = profile.input_ids.clone();
        paths.port = repo.or(profile.repo.as_deref()).and_then(|r| r.rsplit('/').next()).map(paths::plain_name).filter(|n| !n.is_empty());
        let choice_file = paths.path("{data}/.romora-profile.json")?;
        let choices = match std::fs::read_to_string(&choice_file) {
            Ok(t) => serde_json::from_str(&t).map_err(|e| format!("Could not read the saved setup choices: {e}"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Choices::default(),
            Err(e) => return Err(e.to_string().into()),
        };
        let mut digest = Sha256::new(); digest.update(text.as_bytes());
        if let Ok(bytes) = std::fs::read(install.join("romora.json")) { digest.update(bytes); }
        let release = format!("{:x}", digest.finalize());
        Ok(Some(Self { profile, paths, choices, choice_file, release, selected_game: None }))
    }

    pub fn select_game(&mut self, title: &str, host: &mut impl Host) -> Result<(), String> {
        if self.profile.games.is_empty() || self.selected_game.is_some() { return Ok(()); }
        fn normalized(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }
        let title = normalized(title);
        let index = self.profile.games.iter().position(|g| normalized(&g.name) == title)
            .map(Ok).unwrap_or_else(|| host.game(&self.profile.games))?;
        let game = self.profile.games.get(index).ok_or("Invalid game selection")?;
        self.selected_game = Some(game.id.clone());
        let listed: BTreeSet<_> = self.profile.games.iter().flat_map(|g| g.inputs.iter().cloned()).collect();
        self.profile.inputs.retain(|i| !listed.contains(&i.id) || game.inputs.contains(&i.id));
        if let Some(start) = &mut self.profile.start { start.args.extend(game.args.clone()); }
        if let Some(saves) = &game.saves { self.profile.saves = saves.clone(); }
        Ok(())
    }

    /// Unpacked AppImages are replaceable; their writable data belongs to the installed
    /// port's persistent folder, just like a plain archive's recompdata.
    pub fn persistent_data(&mut self, parent: &Path, release: &[u8]) -> Result<(), String> {
        self.paths.data_parent = parent.canonicalize().map_err(|e| e.to_string())?;
        self.paths.values.insert("data".into(), self.paths.data_parent.join("recompdata").to_string_lossy().into_owned());
        self.choice_file = self.paths.path("{data}/.romora-profile.json")?;
        self.choices = match std::fs::read(&self.choice_file) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Choices::default(),
            Err(e) => return Err(e.to_string()),
        };
        let mut digest = Sha256::new(); digest.update(self.release.as_bytes()); digest.update(release);
        self.release = format!("{:x}", digest.finalize());
        Ok(())
    }

    /// Mix owner-level release metadata into the build identity when a catalog
    /// installs the payload below its metadata root (for example `<owned>/app`).
    pub fn include_release_metadata(&mut self, bytes: &[u8]) {
        let mut digest = Sha256::new(); digest.update(self.release.as_bytes()); digest.update(bytes);
        self.release = format!("{:x}", digest.finalize());
    }

    pub fn configure(&mut self, host: &mut impl Host) -> Result<Option<Command>, String> {
        if !self.profile.games.is_empty() && self.selected_game.is_none() { return Err("Select a game from this release before setup".into()); }
        let data = self.paths.path("{data}")?;
        std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
        self.resolve_inputs(host)?;
        // Validate both commands before configuration files or the setup program change anything.
        let command = self.profile.start.as_ref().map(|start| self.command(start)).transpose()?;
        if let Some(prepare) = &self.profile.prepare { self.prepare_command(prepare)?; }
        // Preserve picks for retry even when the project's preparation program fails.
        self.persist()?;
        config::write(&self.profile, &self.paths)?;
        if let Some(prepare) = self.profile.prepare.clone() {
            if let Err(error) = self.prepare(&prepare, host) {
                for line in error.lines() {
                    if let Some(rest) = line.strip_prefix("wrong-input ") {
                        let id = rest.split_whitespace().next().unwrap_or("");
                        if self.profile.inputs.iter().any(|i| i.id == id && i.shared.is_none()) { self.choices.invalid.insert(id.into()); }
                    }
                }
                self.persist()?;
                return Err(error);
            }
        }
        self.persist()?;
        Ok(command)
    }

    pub fn needs_original(&self) -> Result<bool, String> {
        let main = self.profile.inputs.iter().find(|i| i.id == "game").or_else(|| self.profile.inputs.iter().find(|i| matches!(i.role.as_deref().unwrap_or("game"), "game" | "disc")));
        let Some(main) = main else { return Ok(false); };
        if inputs::preplaced(main, &self.paths)?.is_some() { return Ok(false); }
        let Some(prepare) = &self.profile.prepare else { return Ok(true); };
        let runtime = self.profile.start.iter().flat_map(|s| s.args.iter().chain(s.env.values())).any(|s| s.contains("{game}") || s.contains(&format!("{{input:{}}}", main.id))) || main.destination.is_some() || main.into.is_some();
        let complete = self.choices.prepared_release.as_ref() == Some(&self.release)
            && self.choices.prepared_game.as_deref() == self.selected_game.as_deref()
            && prepare.done.iter().map(|p| self.paths.path(p).map(|p| p.exists())).collect::<Result<Vec<_>, _>>()?.iter().all(|p| *p);
        let initial_prebuilt = self.choices.prepared_release.is_none() && self.choices.prepared_inputs.is_none()
            && !prepare.done.is_empty() && prepare.done.iter().map(|p| self.paths.path(p).map(|p| p.exists())).collect::<Result<Vec<_>, _>>()?.iter().all(|p| *p);
        let retained = prepare.keeps_copy && self.profile.folders.get("game").is_some_and(|places| self.paths.place(places).is_ok_and(|p| p.exists()));
        Ok(runtime || !(complete || retained || initial_prebuilt))
    }

    fn persist(&self) -> Result<(), String> {
        std::fs::write(&self.choice_file, serde_json::to_vec_pretty(&self.choices).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }

    fn resolve_inputs(&mut self, host: &mut impl Host) -> Result<(), String> {
        self.paths.values.retain(|key, _| !key.starts_with("input:"));
        let mut delivery = managed::Delivery::new(&self.paths)?;
        let mut selected = BTreeSet::new();
        // Conditional inputs appear only when a selected format requires them.
        let conditional: BTreeSet<_> = self.profile.inputs.iter().flat_map(|i| i.formats.iter()).flat_map(|f| f.requires.iter().cloned()).collect();
        let mut pending: Vec<_> = self.profile.inputs.iter().filter(|i| !conditional.contains(&i.id)).map(|i| i.id.clone()).collect();
        let main = self.profile.inputs.iter().find(|i| i.id == "game")
            .or_else(|| self.profile.inputs.iter().find(|i| matches!(i.role.as_deref().unwrap_or("game"), "game" | "disc"))).map(|i| i.id.clone());
        if let Some(main) = &main { pending.retain(|id| id != main); pending.insert(0, main.clone()); }
        let mut picked_paths = BTreeSet::new();
        let mut included_update = false; let mut included_dlc = false;
        // A previous successful build may no longer need its source files.
        let done = self.profile.prepare.as_ref().map(|p| p.done.iter().map(|s| self.paths.path(s).map(|p| p.exists())).collect::<Result<Vec<_>, _>>()).transpose()?.unwrap_or_default();
        let has_done_outputs = !done.is_empty() && done.iter().all(|p| *p);
        let matching_build = self.choices.prepared_release.as_ref() == Some(&self.release)
            && self.choices.prepared_game.as_deref() == self.selected_game.as_deref();
        let built = matching_build && (done.is_empty() || has_done_outputs)
            || self.choices.prepared_release.is_none() && self.choices.prepared_inputs.is_none() && has_done_outputs;
        let retained = self.profile.prepare.as_ref().is_some_and(|p| p.keeps_copy) && self.profile.folders.get("game").is_some_and(|places| self.paths.place(places).is_ok_and(|p| p.exists()));
        while let Some(id) = pending.first().cloned() {
            pending.remove(0);
            if !selected.insert(id.clone()) { continue; }
            let input = self.profile.inputs.iter().find(|i| i.id == id).ok_or_else(|| format!("Unknown required input {id}"))?;
            if (included_update && input.role.as_deref() == Some("update") || included_dlc && input.role.as_deref() == Some("dlc")) && input.into.is_none() && input.destination.is_none() && input.name.is_none() && input.sha256.is_none() && !self.choices.inputs.contains_key(&id) { continue; }
            if input.optional && self.choices.skipped.contains(&id) { continue; }
            let mut path = self.choices.inputs.get(&id).map(PathBuf::from).filter(|p| p.exists());
            let invalid = self.choices.invalid.contains(&id);
            if invalid { path = None; }
            if path.is_none() && !invalid && main.as_ref() == Some(&id) {
                path = self.paths.values.get("game").map(PathBuf::from).filter(|p| inputs::format(input, p).is_ok());
            }
            if !invalid {
                if let Some(placed) = inputs::preplaced(input, &self.paths)?.filter(|placed| path.as_ref().is_none_or(|p| p.canonicalize().ok() == placed.canonicalize().ok())) {
                    let selected_format = if input.extract.is_some() {
                        input.formats.iter().find(|f| f.kind == "file").ok_or("An extracted input needs an accepted file format")?
                    } else { inputs::format(input, &placed)? };
                    pending.extend(selected_format.requires.iter().cloned());
                    let canonical = placed.canonicalize().map_err(|e| e.to_string())?;
                    if !picked_paths.insert(canonical.clone()) { return Err("The same file or folder cannot fill two setup inputs".into()); }
                    if input.extract.is_none() {
                        match inputs::verify(input, &placed)? {
                            Some(label) => { self.choices.verified_dumps.insert(id.clone(), label); }
                            None => { self.choices.verified_dumps.remove(&id); }
                        }
                    }
                    let meta = placed.metadata().map_err(|e| e.to_string())?;
                    self.choices.checked.insert(id.clone(), format!("{}:{}:{:?}:{}", canonical.display(), meta.len(), meta.modified().ok(), self.release));
                    delivery.keep_under(&placed);
                    self.paths.values.insert(format!("input:{id}"), placed.to_string_lossy().into_owned());
                    if main.as_ref() == Some(&id) { self.paths.values.insert("game".into(), placed.to_string_lossy().into_owned()); }
                    continue;
                }
            }
            let runtime = self.profile.start.iter().flat_map(|s| s.args.iter().chain(s.env.values())).any(|arg| arg.contains(&format!("{{input:{id}}}")) || (main.as_ref() == Some(&id) && arg.contains("{game}"))) || input.into.is_some() || input.destination.is_some();
            if path.is_none() && (built || retained) && !runtime { continue; }
            if path.is_none() { path = host.pick(input)?; }
            let Some(path) = path else {
                if input.optional { self.choices.skipped.insert(id.clone()); continue; }
                return Err(format!("{} is required before this game can start", input.label));
            };
            let format = inputs::format(input, &path)?;
            let canonical = path.canonicalize().map_err(|e| e.to_string())?;
            if !picked_paths.insert(canonical.clone()) { return Err("The same file or folder cannot fill two setup inputs".into()); }
            pending.extend(format.requires.iter().cloned());
            host.progress(&format!("Checking {}", input.label));
            let meta = path.metadata().map_err(|e| e.to_string())?;
            let check_stamp = format!("{}:{}:{:?}:{}", canonical.display(), meta.len(), meta.modified().ok(), self.release);
            if self.choices.checked.get(&id) != Some(&check_stamp) {
                match inputs::verify(input, &path) {
                    Ok(Some(label)) => { self.choices.verified_dumps.insert(id.clone(), label); }
                    Ok(None) => { self.choices.verified_dumps.remove(&id); }
                    Err(error) => {
                    self.choices.inputs.insert(id.clone(), path.to_string_lossy().into_owned());
                    self.choices.invalid.insert(id.clone()); self.persist()?;
                    return Err(error);
                    }
                }
                self.choices.checked.insert(id.clone(), check_stamp);
            }
            if main.as_ref() == Some(&id) && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("nup")) && input.formats.iter().any(|f| f.extensions.iter().any(|e| e.eq_ignore_ascii_case("nup"))) {
                let info = nup::read(&path)?; included_update = info.update;
                included_dlc = info.dlc_count >= self.profile.inputs.iter().filter(|i| i.role.as_deref() == Some("dlc")).count();
            }
            let installed = inputs::place(input, &path, &self.paths, &mut delivery)?;
            self.choices.inputs.insert(id.clone(), path.to_string_lossy().into_owned());
            self.choices.invalid.remove(&id);
            self.paths.values.insert(format!("input:{id}"), installed.to_string_lossy().into_owned());
            if main.as_ref() == Some(&id) { self.paths.values.insert("game".into(), installed.to_string_lossy().into_owned()); }
        }
        delivery.finish()?;
        Ok(())
    }

    fn command(&self, step: &Step) -> Result<Command, String> {
        let program = self.paths.program(&step.program)?;
        let mut env = self.default_environment();
        for (key, value) in &step.env {
            let upper = key.to_ascii_uppercase();
            if upper.starts_with("RECOMPLAUNCHER") || ["PATH", "TEMP", "TMP", "TMPDIR", "HOME", "USERPROFILE", "LD_PRELOAD", "LD_LIBRARY_PATH", "DYLD_INSERT_LIBRARIES"].contains(&upper.as_str()) { continue; }
            if key.is_empty() || key.len() > 64 || key.starts_with(|c: char| c.is_ascii_digit()) || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { return Err(format!("Invalid environment variable {key}")); }
            if !self.paths.missing_input(value) { env.insert(key.clone(), self.paths.fill(value)?); }
        }
        Ok(Command { program, args: self.paths.args(&step.args)?, cwd: self.paths.install.clone(), env, completion: None })
    }

    pub fn default_environment(&self) -> BTreeMap<String, String> {
        BTreeMap::from([
            ("RECOMPLAUNCHER".into(), "1".into()),
            ("RECOMPLAUNCHER_DATA".into(), self.paths.values["data"].clone()),
            ("RECOMPLAUNCHER_VERSION".into(), env!("CARGO_PKG_VERSION").into()),
            ("ROMORA_VERSION".into(), env!("CARGO_PKG_VERSION").into()),
            ("RECOMPLAUNCHER_MODE".into(), self.paths.values.get("mode").cloned().unwrap_or("desktop".into())),
            ("RECOMPLAUNCHER_PAD".into(), self.paths.values.get("pad").cloned().unwrap_or("xbox".into())),
        ])
    }

    fn prepare_command(&self, prepare: &Preparation) -> Result<Command, String> {
        self.command(&Step { program: prepare.program.clone(), args: prepare.args.clone(), env: prepare.env.clone() })
    }

    fn prepare(&mut self, prepare: &Preparation, host: &mut impl Host) -> Result<(), String> {
        let done: Vec<_> = prepare.done.iter().map(|p| self.paths.path(p)).collect::<Result<_, _>>()?;
        // A multi-game release may share one manifest but produce different builds.
        // Optional preparation arguments also affect output, so persist them as inputs.
        let mut command = self.prepare_command(prepare)?;
        for option in &prepare.options {
            let os = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" };
            if option.os.as_ref().is_some_and(|list| !list.iter().any(|s| s == os)) || option.gpu.as_deref().is_some_and(|gpu| host.gpu() != Some(gpu)) { continue; }
            let enabled = match self.choices.options.get(&option.id) { Some(v) => *v, None => host.option(option)? };
            self.choices.options.insert(option.id.clone(), enabled);
            if option.required && !enabled { return Err(format!("Setup requires accepting {}", option.label)); }
            if enabled { command.args.extend(self.paths.args(&option.args)?); }
        }
        let mut signature_parts = vec![format!("game={}", self.selected_game.as_deref().unwrap_or(""))];
        signature_parts.extend(self.choices.inputs.iter().map(|(id, path)| {
            // Use the verified pick stamp both before and after an intentionally
            // discarded source copy; hashing only while present made a successful
            // preparation look stale as soon as that copy was removed.
            let content = self.choices.checked.get(id).cloned().unwrap_or_default();
            format!("input:{id}:{path}:{content}")
        }));
        signature_parts.extend(self.choices.skipped.iter().map(|id| format!("skipped:{id}")));
        signature_parts.extend(self.choices.options.iter().map(|(id, enabled)| format!("option:{id}:{enabled}")));
        let signature = signature_parts.join("\n");
        if self.choices.prepared_release.as_ref() == Some(&self.release)
            && self.choices.prepared_game.as_deref() == self.selected_game.as_deref()
            && self.choices.prepared_inputs.as_ref() == Some(&signature) && done.iter().all(|p| p.exists()) { return Ok(()); }
        // A fully populated output can be a prebuilt release on first install.
        // Reuse it only once; subsequent release or game changes must rebuild.
        if self.choices.prepared_release.is_none() && self.choices.prepared_inputs.is_none() && !done.is_empty() && done.iter().all(|p| p.exists()) {
            self.choices.prepared_release = Some(self.release.clone());
            self.choices.prepared_game = self.selected_game.clone();
            self.choices.prepared_inputs = Some(signature);
            return Ok(());
        }
        host.progress(prepare.label.as_deref().unwrap_or("Preparing the game"));
        let temporary = std::env::temp_dir().join(format!("romora-prepare-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));
        std::fs::create_dir(&temporary).map_err(|e| e.to_string())?;
        for key in ["TEMP", "TMP", "TMPDIR"] { command.env.insert(key.into(), temporary.to_string_lossy().into_owned()); }
        if !done.is_empty() {
            command.completion = Some(Completion { markers: done.iter().map(|path| Ok((path.clone(), MarkerStamp::read(path)?))).collect::<Result<_, String>>()? });
        }
        let result = host.run(&command);
        let _ = std::fs::remove_dir_all(temporary);
        result?;
        if done.iter().any(|p| !p.exists()) { return Err("The preparation program finished without creating its declared output files".into()); }
        self.choices.prepared_release = Some(self.release.clone());
        self.choices.prepared_game = self.selected_game.clone();
        self.choices.prepared_inputs = Some(signature);
        Ok(())
    }

    pub fn save_bridge(&self, dir: &Path, id: &str) -> Result<Saves, String> { Saves::new(&self.profile, &self.paths, dir, id) }
    pub fn verifications(&self) -> Vec<String> { self.choices.verified_dumps.values().map(|label| format!("Verified copy: {label}")).collect() }
}

#[cfg(test)] mod tests;
#[cfg(test)] mod format_tests;
#[cfg(test)] mod fixtures;

/// Whether a profile's `repo` names `repo` (`owner/name`). Projects off GitHub may write it
/// with their forge in front (`git.example.dev/owner/name`, or as an https address).
fn same_repo(declared: &str, repo: &str) -> bool {
    let declared = declared.trim().trim_end_matches('/');
    let declared = declared.strip_prefix("https://").unwrap_or(declared);
    let parts: Vec<&str> = declared.split('/').collect();
    let short = match parts.as_slice() {
        [host, owner, name] if host.contains('.') => format!("{owner}/{name}"),
        _ => declared.to_string(),
    };
    short.eq_ignore_ascii_case(repo)
}
