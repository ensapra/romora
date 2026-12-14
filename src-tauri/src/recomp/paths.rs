use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};
use super::profile::Place;

#[derive(Clone, Debug)]
pub struct Paths {
    pub install: PathBuf,
    pub values: BTreeMap<String, String>,
    pub data_parent: PathBuf,
    pub input_ids: BTreeSet<String>,
    /// The port's own name (its repository's), lowercase letters and digits only. Writes
    /// under a user settings folder go only into a folder named after it.
    pub port: Option<String>,
    /// User folders the port is told on its command line (`--profile {config}/Longshot`), kept
    /// inside the port's own data folder instead (see `Setup::keep_told_folders_in_ports`).
    pub portable: BTreeSet<String>,
}

/// `path` without Windows' `\\?\` prefix when it is a plain drive path (`\\?\C:\...`), so
/// `/` written after it in a manifest still separates folders for the program it is passed to.
pub fn plain_os_path(path: &str) -> String {
    match path.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') && rest.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) => rest.to_string(),
        _ => path.to_string(),
    }
}

/// The user folder roots a manifest may name.
pub const USER_ROOTS: [&str; 6] = ["home", "documents", "local", "roaming", "appdata", "config"];

/// Letters and digits of `s`, lowercase: `Zelda 64: Recompiled` -> `zelda64recompiled`.
pub fn plain_name(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

pub fn relative(root: &Path, value: &str) -> Result<PathBuf, String> {
    let value = value.replace('\\', "/");
    let path = Path::new(&value);
    if value.is_empty() || value.contains(':') || path.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err(format!("Unsafe manifest path: {value}"));
    }
    let result = root.join(path);
    confined(root, &result)?;
    Ok(result)
}

/// Check existing ancestors too, so a link cannot redirect a write outside its root.
pub fn confined(root: &Path, path: &Path) -> Result<(), String> {
    if !path.starts_with(root) { return Err(format!("Manifest path leaves its folder: {}", path.display())); }
    let mut root_anchor = root.to_path_buf();
    loop {
        match std::fs::symlink_metadata(&root_anchor) {
            Ok(meta) if meta.file_type().is_symlink() => return Err(format!("Manifest root contains a symbolic link: {}", root_anchor.display())),
            Ok(_) => break,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => root_anchor = root_anchor.parent().ok_or("Manifest root has no existing ancestor")?.to_path_buf(),
            Err(e) => return Err(e.to_string()),
        }
    }
    let canonical_anchor = root_anchor.canonicalize().map_err(|e| e.to_string())?;
    // Inspect each existing component without following links. `exists()` follows
    // links and reports false for dangling symlinks, which could then be replaced.
    let suffix = path.strip_prefix(&root_anchor).map_err(|_| format!("Manifest path leaves its folder: {}", path.display()))?.to_path_buf();
    let mut ancestor = root_anchor;
    let mut last_existing = ancestor.clone();
    for component in suffix.components() {
        if let Component::Normal(name) = component {
            ancestor.push(name);
            match std::fs::symlink_metadata(&ancestor) {
                Ok(meta) if meta.file_type().is_symlink() => return Err(format!("Manifest path contains a symbolic link: {}", ancestor.display())),
                Ok(meta) if meta.is_dir() || ancestor == path && meta.is_file() => { last_existing = ancestor.clone(); },
                Ok(_) => return Err(format!("Manifest path has an incompatible component: {}", ancestor.display())),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(e) => return Err(e.to_string()),
            }
        }
    }
    if !last_existing.canonicalize().map_err(|e| e.to_string())?.starts_with(canonical_anchor) {
        return Err(format!("Manifest path leaves its folder: {}", path.display()));
    }
    Ok(())
}

impl Paths {
    pub fn new(install: &Path, game: &Path) -> Result<Self, String> {
        let install = install.canonicalize().map_err(|e| e.to_string())?;
        let game = game.canonicalize().unwrap_or_else(|_| game.to_path_buf());
        let mut values = BTreeMap::from([
            ("install".into(), install.to_string_lossy().into_owned()),
            ("data".into(), install.join("recompdata").to_string_lossy().into_owned()),
            ("game".into(), game.to_string_lossy().into_owned()),
        ]);
        if !game.exists() { values.remove("game"); }
        Ok(Self { data_parent: install.clone(), install, values, input_ids: BTreeSet::new(), port: None, portable: BTreeSet::new() })
    }

    pub fn fill(&self, text: &str) -> Result<String, String> {
        let mut out = String::new();
        let mut rest = text;
        while let Some(at) = rest.find('{') {
            out.push_str(&rest[..at]);
            let end = rest[at..].find('}').ok_or_else(|| format!("Unclosed placeholder in {text}"))? + at;
            let key = &rest[at + 1..end];
            out.push_str(self.values.get(key).ok_or_else(|| format!("Unsupported or missing manifest value {{{key}}}"))?);
            rest = &rest[end + 1..];
        }
        out.push_str(rest);
        Ok(out)
    }

    /// Missing optional inputs remove the whole argument, including an attached flag.
    pub fn args(&self, args: &[String]) -> Result<Vec<String>, String> {
        args.iter().filter(|arg| !self.missing_input(arg))
            .map(|arg| self.fill(arg)).collect()
    }

    pub fn missing_input(&self, text: &str) -> bool {
        (text.contains("{game}") && !self.values.contains_key("game")) || text.split("{input:").skip(1).filter_map(|s| s.split_once('}'))
            .any(|(id, _)| self.input_ids.contains(id) && !self.values.contains_key(&format!("input:{id}")))
    }

    pub fn path(&self, text: &str) -> Result<PathBuf, String> {
        // Validate before expansion: an input path may legitimately be outside install.
        let normalized = text.replace('\\', "/");
        if normalized.split('/').any(|p| p == "..") {
            return Err(format!("Parent paths are not allowed in {text}"));
        }
        if !text.starts_with('{') {
            return relative(&self.install, text);
        }
        let end = text.find('}').ok_or("Invalid manifest path")?;
        let key = &text[1..end];
        if !["install", "data", "home", "local", "roaming", "appdata", "config", "documents"].contains(&key) {
            return Err(format!("Unsupported manifest path root {{{key}}}"));
        }
        if text.len() > end + 1 && !matches!(text.as_bytes()[end + 1], b'/' | b'\\') {
            return Err(format!("Invalid path after {{{key}}}"));
        }
        let root = PathBuf::from(self.values.get(key).ok_or_else(|| format!("No {{{key}}} folder on this device"))?);
        let suffix = normalized.get(end + 1..).unwrap_or("").trim_start_matches('/');
        let path = if suffix.is_empty() { root.clone() } else { relative_unchecked(&root, suffix)? };
        // data (and user folders kept inside it) may not exist yet: check against the install's
        // existing ancestors.
        if self.portable.contains(key) {
            confined(&PathBuf::from(plain_os_path(&self.data_parent.to_string_lossy())), &path)?;
        } else {
            confined(if key == "data" { &self.data_parent } else { &root }, &path)?;
        }
        Ok(path)
    }

    /// Manifest paths under user profile roots are readable for discovery and
    /// conditions. Writes go to the installed port and its data, or, under a settings or
    /// documents folder (`{config}`, `{appdata}`, `{roaming}`, `{local}`, `{documents}`), only
    /// into the port's own folder there: its first folder must be named after the port
    /// (`{config}/Longshot/...` for MagicBeanDev/Longshot). Never the home folder itself, nor
    /// another program's folder (autostart, shell or system settings).
    pub fn writable_path(&self, text: &str) -> Result<PathBuf, String> {
        if text.starts_with('{') {
            let end = text.find('}').ok_or("Invalid manifest path")?;
            let key = &text[1..end];
            if key != "install" && key != "data" && !self.portable.contains(key) {
                let profile_root = ["config", "appdata", "roaming", "local", "documents"].contains(&key);
                let first = text[end + 1..].replace('\\', "/");
                let first = first.split('/').find(|p| !p.is_empty() && *p != ".").unwrap_or("");
                if !profile_root || !self.owns_folder(first) {
                    return Err(format!("Manifest writes are not allowed under {{{key}}} except in the port's own folder"));
                }
            }
        }
        self.path(text)
    }

    /// Whether `folder` is the port's own: its name holds the port's name or the other way
    /// round (`Zelda64Recompiled` for Zelda64Recomp), at least four letters or digits long.
    fn owns_folder(&self, folder: &str) -> bool {
        let (Some(port), folder) = (self.port.as_deref(), plain_name(folder)) else { return false };
        port.len() >= 4 && folder.len() >= 4 && (folder.contains(port) || port.contains(&folder))
    }

    pub fn place(&self, places: &[Place]) -> Result<PathBuf, String> {
        for place in places {
            if place.condition.as_ref().map(|p| self.path(p).map(|p| p.exists())).transpose()?.unwrap_or(true) {
                return self.path(&place.path);
            }
        }
        Err("No configuration path in recomplauncher.json applies on this device".into())
    }

    pub fn writable_place(&self, places: &[Place]) -> Result<PathBuf, String> {
        for place in places {
            if place.condition.as_ref().map(|p| self.path(p).map(|p| p.exists())).transpose()?.unwrap_or(true) {
                return self.writable_path(&place.path);
            }
        }
        Err("No configuration path in recomplauncher.json applies on this device".into())
    }

    pub fn program(&self, candidates: &[String]) -> Result<PathBuf, String> {
        for candidate in candidates {
            if let Some(path) = self.program_path(candidate) { return Ok(path); }
            if candidate.to_ascii_lowercase().ends_with(".appimage") {
                if let Some(app_run) = self.program_path("AppRun") { return Ok(app_run); }
                let mut images = std::fs::read_dir(&self.install).map_err(|e| e.to_string())?.filter_map(Result::ok)
                    .map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("appimage")));
                if let Some(image) = images.next() { if images.next().is_none() {
                    if let Ok(relative) = image.strip_prefix(&self.install) {
                        if let Some(path) = self.program_path(&relative.to_string_lossy()) { return Ok(path); }
                    }
                } }
            }
        }
        Err(format!("None of the manifest's programs are installed: {}", candidates.join(", ")))
    }

    /// Programs may be packaged as an internal symlink (notably AppRun). Resolve
    /// the target for containment checks, but return the declared entrypoint path.
    fn program_path(&self, candidate: &str) -> Option<PathBuf> {
        let path = relative_unchecked(&self.install, candidate).ok()?;
        let target = path.canonicalize().ok()?;
        (target.starts_with(&self.install) && target.is_file()).then_some(path)
    }
}

fn relative_unchecked(root: &Path, value: &str) -> Result<PathBuf, String> {
    if value.contains(':') || Path::new(value).components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
        return Err(format!("Unsafe manifest path: {value}"));
    }
    Ok(root.join(value))
}
