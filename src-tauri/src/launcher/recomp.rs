//! Desktop services for the portable manifest engine. All dialogs and disk-heavy work
//! run on a worker thread, leaving the controller UI and event loop responsive.
use std::path::{Path, PathBuf};
use std::collections::BTreeMap;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use crate::recomp::{self, Host, LoadError, Setup, profile::{Input, PrepareOption}};

pub struct Prepared {
    pub command: Option<super::spec::Command>,
    pub saves: recomp::Saves,
    pub exit_codes: BTreeMap<String, String>,
    pub notes: Vec<String>,
    pub manages_saves: bool,
    pub fallback_env: Vec<(String, String)>,
}

pub async fn needs_original(install: &Path, game: &Path, repo: &str) -> Result<bool, String> {
    let (install, game, repo) = (install.to_path_buf(), game.to_path_buf(), repo.to_string());
    tauri::async_runtime::spawn_blocking(move || load(&install, &game, &repo)?.setup.map_or(Ok(true), |setup| setup.needs_original())).await.map_err(|e| e.to_string())?
}

#[derive(Clone)]
struct ProfileLocation { source: PathBuf, runtime: PathBuf, data_parent: PathBuf, metadata_root: PathBuf, persistent_data: bool }
struct ProfileDiscovery { locations: Vec<ProfileLocation>, appimage_root: Option<PathBuf> }

pub(super) fn metadata_root(install: &Path) -> &Path {
    if install.join("romora.json").is_file() { install }
    else { install.parent().filter(|parent| parent.join("romora.json").is_file()).unwrap_or(install) }
}

fn profile_locations(install: &Path) -> Result<ProfileDiscovery, String> {
    let owner = metadata_root(install).to_path_buf();
    let mut locations = Vec::new();
    #[cfg(target_os = "linux")]
    let appimage_root = extract_appimage(&owner)?;
    #[cfg(not(target_os = "linux"))]
    let appimage_root: Option<PathBuf> = None;

    if let Some(runtime) = &appimage_root {
        let embedded = runtime.join("recomplauncher.json");
        if embedded.is_file() {
            locations.push(ProfileLocation { source: runtime.clone(), runtime: runtime.clone(), data_parent: owner.clone(), metadata_root: owner.clone(), persistent_data: true });
        }
    }
    let runtime = appimage_root.clone().unwrap_or_else(|| install.to_path_buf());
    for source in [install.to_path_buf(), owner.clone()] {
        if source.join("recomplauncher.json").is_file() && !locations.iter().any(|loc| loc.source == source) {
            locations.push(ProfileLocation { source, runtime: runtime.clone(), data_parent: owner.clone(), metadata_root: owner.clone(), persistent_data: appimage_root.is_some() });
        }
    }
    if appimage_root.is_none() {
        let wrapped: Vec<_> = std::fs::read_dir(install).map_err(|e| e.to_string())?.filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()) && entry.path().join("recomplauncher.json").is_file())
            .map(|entry| entry.path()).collect();
        if wrapped.len() == 1 {
            locations.push(ProfileLocation { source: wrapped[0].clone(), runtime: wrapped[0].clone(), data_parent: install.to_path_buf(), metadata_root: owner, persistent_data: true });
        }
    }
    Ok(ProfileDiscovery { locations, appimage_root })
}

/// `problem` says why a profile that is there could not be used, when none could.
struct Loaded { setup: Option<Setup>, problem: Option<String>, appimage_root: Option<PathBuf> }

fn load(install: &Path, game: &Path, repo: &str) -> Result<Loaded, String> {
    let discovery = profile_locations(install)?;
    let (mut foreign, mut problem) = (None, None);
    for location in &discovery.locations {
        match Setup::load_from(&location.source, &location.runtime, game, repo) {
            Ok(Some(setup)) => return finish(location, setup, discovery.appimage_root),
            Ok(None) => continue,
            Err(LoadError::ForeignRepo(why)) => { foreign.get_or_insert(location); problem.get_or_insert(why); }
            Err(LoadError::Unusable(why)) => { problem.get_or_insert(why); }
            Err(error) => return Err(error.into()),
        }
    }
    // The port's own profile naming another repository usually means the project moved or was
    // renamed; it still describes the files installed here, so use it rather than none.
    if let Some(location) = foreign {
        match Setup::load_from_any_repo(&location.source, &location.runtime, game) {
            Ok(Some(setup)) => return finish(location, setup, discovery.appimage_root),
            Ok(None) | Err(LoadError::Unusable(_)) | Err(LoadError::ForeignRepo(_)) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(Loaded { setup: None, problem, appimage_root: discovery.appimage_root })
}

fn finish(location: &ProfileLocation, mut setup: Setup, appimage_root: Option<PathBuf>) -> Result<Loaded, String> {
    let version = std::fs::read(location.metadata_root.join("romora.json")).unwrap_or_default();
    if location.persistent_data {
        setup.persistent_data(&location.data_parent, &version)?;
    } else if location.metadata_root != location.runtime {
        setup.include_release_metadata(&version);
    }
    Ok(Loaded { setup: Some(setup), problem: None, appimage_root })
}

pub async fn has_profile(install: &Path) -> Result<bool, String> {
    let install = install.to_path_buf();
    tauri::async_runtime::spawn_blocking(move || Ok(!profile_locations(&install)?.locations.is_empty()))
        .await.map_err(|e| e.to_string())?
}

pub fn appimage_fallback(root: &Path) -> Result<Option<(PathBuf, Vec<(String, String)>)>, String> {
    let is_appimage = root.components().any(|component| component.as_os_str().to_string_lossy() == ".romora-appimage");
    if !is_appimage { return Ok(None); }
    let paths = recomp::paths::Paths::new(root, root)?;
    let program = match paths.program(&["AppRun".into()]) { Ok(program) => program, Err(_) => return Ok(None) };
    Ok(Some((program, appimage_environment(root))))
}

/// Captures files the port already has before RomM sync can restore or replace them.
pub struct Pending { setup: Setup, pub saves: recomp::Saves }
/// `problem`: why the port's profile could not be used, when `pending` is None because of it.
pub struct Begun { pub needs_original: bool, pub pending: Option<Pending>, pub problem: Option<String>, pub appimage_root: Option<PathBuf> }

pub async fn begin(app: &AppHandle, install: &Path, game: &crate::library::GameFile, manifest: &crate::catalog::Manifest, repo: &str, pad: Option<&str>, reconfigure: bool) -> Result<Begun, String> {
    let (app, install, game_path, save_dir, id, title, name, port, repo) = (app.clone(), install.to_path_buf(), game.path.clone(), game.save_dir.clone(), game.id.clone(), game.title.clone(), manifest.name.clone(), manifest.id.clone(), repo.to_string());
    let pad = if pad == Some("playstation") { "playstation" } else { "xbox" }.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let loaded = load(&install, &game_path, &repo)?;
        let Some(mut setup) = loaded.setup else { return Ok(Begun { needs_original: true, pending: None, problem: loaded.problem, appimage_root: loaded.appimage_root }); };
        for (key, path) in [("home", app.path().home_dir()), ("documents", app.path().document_dir()), ("local", app.path().local_data_dir()), ("roaming", app.path().data_dir()), ("appdata", app.path().data_dir()), ("config", app.path().config_dir())] {
            if let Ok(path) = path { setup.paths.values.insert(key.into(), path.to_string_lossy().into_owned()); }
        }
        setup.keep_told_folders_in_ports()?;
        setup.paths.values.insert("pad".into(), pad);
        let fullscreen = app.get_webview_window("main").is_some_and(|w| w.is_fullscreen().unwrap_or(false));
        setup.paths.values.insert("mode".into(), if fullscreen { "bigpicture" } else { "desktop" }.into());
        let (gpu, rtx) = gpu();
        let mut host = Desktop { app, id, name, gpu, rtx, setup_only: false };
        setup.select_game(&title, &mut host)?;
        if reconfigure { setup.reconfigure(); }
        let needs_original = setup.needs_original()?;
        let saves = setup.save_bridge(&save_dir, &port)?;
        saves.collect()?;
        Ok(Begun { needs_original, pending: Some(Pending { setup, saves }), problem: None, appimage_root: loaded.appimage_root })
    }).await.map_err(|e| e.to_string())?
}

/// The type-2 AppImage runtime's extract-only operation handles its own SquashFS or
/// DwarFS compression without FUSE. Never use it for files merely named .AppImage.
pub(super) fn extract_appimage(owner: &Path) -> Result<Option<PathBuf>, String> {
    // Prefer the embedded profile for the AppImage currently recorded by Romora. Old
    // versioned assets can remain beside it after an overlay update.
    if cfg!(target_os = "linux") {
    use std::io::Read;
    use sha2::{Digest, Sha256};
    let mut images: Vec<_> = std::fs::read_dir(owner).map_err(|e| e.to_string())?.filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()) && e.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("appimage"))).collect();
    let selected = std::fs::read_to_string(owner.join("romora.json")).ok().and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|metadata| metadata["path"].as_str().map(PathBuf::from)).map(|path| if path.is_absolute() { path } else { owner.join(path) })
        .filter(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("appimage")) && recomp::paths::confined(owner, path).is_ok());
    let image = if let Some(selected) = selected { Some(selected) }
        else if images.len() == 1 { Some(images.remove(0).path()) }
        else { None };
    if let Some(image) = image {
    let mut header = [0; 11];
    if std::fs::File::open(&image).and_then(|mut f| f.read_exact(&mut header)).is_ok() && &header[..4] == b"\x7fELF" && &header[8..11] == b"AI\x02" {
    let version = std::fs::read(owner.join("romora.json")).unwrap_or_default();
    let metadata = image.metadata().map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    hash.update(version);
    hash.update(metadata.len().to_le_bytes());
    let mut image_file = std::fs::File::open(&image).map_err(|e| e.to_string())?;
    let mut chunk = [0u8; 128 * 1024];
    loop {
        let count = image_file.read(&mut chunk).map_err(|e| format!("Could not hash AppImage: {e}"))?;
        if count == 0 { break; }
        hash.update(&chunk[..count]);
    }
    let digest = format!("{:x}", hash.finalize());
    let cache = recomp::paths::relative(owner, &format!(".romora-appimage/{digest}"))?;
    let root = cache.join("squashfs-root");
    let ready = cache.join(".ready");
    let cached = std::fs::read_to_string(&ready).is_ok_and(|value| value == digest)
        && root.is_dir() && root.join("AppRun").is_file();
    if !cached {
        std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
        if root.exists() { std::fs::remove_dir_all(&root).map_err(|e| format!("Could not clear an incomplete AppImage extraction: {e}"))?; }
        let command = super::spec::Command { program: image, args: vec!["--appimage-extract".into()], cwd: cache.clone(), env: vec![], completion: None };
        super::process::run_setup(&command)?;
        if !root.is_dir() || !root.join("AppRun").is_file() { return Err("The AppImage did not produce an unpacked AppRun program".into()); }
        let marker = ready.with_extension("tmp");
        std::fs::write(&marker, &digest).map_err(|e| e.to_string())?;
        std::fs::rename(marker, ready).map_err(|e| e.to_string())?;
    }
    recomp::paths::confined(owner, &root)?;
    return Ok(Some(root));
    }
    }
    }
    Ok(None)
}

struct Desktop { app: AppHandle, id: String, name: String, gpu: Option<String>, rtx: bool, setup_only: bool }
impl Host for Desktop {
    fn pick(&mut self, input: &Input) -> Result<Option<PathBuf>, String> {
        if input.shared.as_deref() == Some("nvidia.dlss") {
            if !cfg!(windows) || !self.rtx { return Ok(None); }
            if !self.app.dialog().message("Download the optional DLSS runtime from NVIDIA?").title(&self.name).buttons(MessageDialogButtons::YesNo).blocking_show() { return Ok(None); }
            return match self.dlss() {
                Ok(path) => Ok(Some(path)),
                Err(_) => { self.progress("DLSS could not be downloaded and verified. Setup will continue without it."); Ok(None) }
            };
        }
        let shared_key = input.shared.as_deref() == Some("wiiu.common-key");
        let key_path = self.app.path().app_data_dir().map_err(|e| e.to_string())?.join("shared-keys/wiiu.common-key/common.key");
        if shared_key && key_path.is_file() { return Ok(Some(key_path)); }
        let folder = input.formats.iter().any(|f| f.kind == "folder");
        let file = input.formats.iter().any(|f| f.kind == "file");
        let folder = folder && (!file || self.app.dialog().message(format!("{}\n\nChoose a folder? Select No to choose a file.", input.label)).title(&self.name).buttons(MessageDialogButtons::YesNo).blocking_show());
        let mut picker = self.app.dialog().file().set_title(&input.label);
        if let Some(help) = &input.help { self.progress(help); }
        if !folder {
            let extensions: Vec<_> = input.formats.iter().filter(|f| f.kind == "file").flat_map(|f| f.extensions.iter().map(String::as_str)).collect();
            if !extensions.is_empty() { picker = picker.add_filter(&input.label, &extensions); }
        }
        let picked = if folder { picker.blocking_pick_folder() } else { picker.blocking_pick_file() };
        let picked = picked.map(|p| p.into_path().map_err(|e| e.to_string())).transpose()?;
        if shared_key {
            if let Some(path) = &picked {
                let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
                if bytes.len() != 16 && !std::str::from_utf8(&bytes).is_ok_and(|s| s.trim().len() == 32 && s.trim().bytes().all(|b| b.is_ascii_hexdigit())) { return Err("The common key must contain 16 bytes or 32 hexadecimal digits".into()); }
                std::fs::create_dir_all(key_path.parent().ok_or("Invalid shared key directory")?).map_err(|e| e.to_string())?;
                let mut options = std::fs::OpenOptions::new(); options.create_new(true).write(true);
                #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; options.mode(0o600); }
                use std::io::Write;
                options.open(&key_path).and_then(|mut f| f.write_all(&bytes)).map_err(|e| e.to_string())?;
                return Ok(Some(key_path));
            }
        }
        Ok(picked)
    }
    fn option(&mut self, option: &PrepareOption) -> Result<bool, String> {
        let mut text = option.label.clone();
        if let Some(note) = &option.note { text.push_str(&format!("\n\n{note}")); }
        if let Some(license) = &option.license { text.push_str(&format!("\n\nAccept {}?\n{}", license.name, license.url)); }
        Ok(self.app.dialog().message(text).title(&self.name).buttons(MessageDialogButtons::YesNo).blocking_show())
    }
    fn run(&mut self, command: &recomp::Command) -> Result<(), String> {
        super::process::run_setup(&convert_appimage(Some(command.clone())).expect("present setup command"))
    }
    fn progress(&mut self, message: &str) {
        if self.setup_only { super::emit_setup_status(&self.app, &self.id, super::Stage::Preparing, Some(message.into())); }
        else { super::emit(&self.app, &self.id, super::Stage::Preparing, Some(&self.name), Some(message.into()), None); }
    }
    fn gpu(&self) -> Option<&str> { self.gpu.as_deref().filter(|v| *v != "nvidia" || self.rtx) }
    fn game(&mut self, games: &[recomp::profile::Subgame]) -> Result<usize, String> {
        for (index, game) in games.iter().enumerate() {
            if self.app.dialog().message(format!("Set up {}?", game.name)).title(&self.name).buttons(MessageDialogButtons::YesNo).blocking_show() { return Ok(index); }
        }
        Err("Game selection cancelled".into())
    }
}

fn output(command: &mut std::process::Command) -> Option<String> {
    #[cfg(windows)] { use std::os::windows::process::CommandExt; command.creation_flags(0x08000000); }
    command.stdin(std::process::Stdio::null()).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
}

fn gpu() -> (Option<String>, bool) {
    let mut command = std::process::Command::new(if cfg!(windows) { "powershell.exe" } else { "nvidia-smi" });
    if cfg!(windows) { command.args(["-NoProfile", "-NonInteractive", "-Command", "Get-CimInstance Win32_VideoController | Select-Object -ExpandProperty Name"]); }
    else { command.args(["--query-gpu=name", "--format=csv,noheader"]); }
    let name = output(&mut command).unwrap_or_default().to_ascii_lowercase();
    let vendor = gpu_vendor(&name).or_else(|| if cfg!(target_os = "linux") { linux_gpu_vendor() } else { None });
    let rtx = name.contains("rtx");
    (vendor, rtx)
}

fn gpu_vendor(name: &str) -> Option<String> {
    let name = name.to_ascii_lowercase();
    if name.contains("nvidia") || name.contains("geforce") || name.contains("rtx") { Some("nvidia".into()) }
    else if name.contains("amd") || name.contains("radeon") { Some("amd".into()) }
    else { None }
}

#[cfg(target_os = "linux")]
fn linux_gpu_vendor() -> Option<String> {
    let entries = std::fs::read_dir("/sys/class/drm").ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("card") || !name[4..].chars().all(|c| c.is_ascii_digit()) { continue; }
        let Ok(vendor) = std::fs::read_to_string(entry.path().join("device/vendor")) else { continue; };
        match vendor.trim().to_ascii_lowercase().as_str() {
            "0x10de" => return Some("nvidia".into()),
            "0x1002" | "0x1022" => return Some("amd".into()),
            _ => {}
        }
    }
    None
}

#[cfg(not(target_os = "linux"))]
fn linux_gpu_vendor() -> Option<String> { None }

#[cfg(test)]
mod gpu_tests {
    use super::gpu_vendor;

    #[test]
    fn identifies_gpu_vendors_and_rtx_names() {
        assert_eq!(gpu_vendor("NVIDIA GeForce RTX 4070"), Some("nvidia".into()));
        assert_eq!(gpu_vendor("AMD Radeon RX 7900 XTX"), Some("amd".into()));
        assert_eq!(gpu_vendor("Intel Arc"), None);
    }
}

#[cfg(all(test, target_os = "linux"))]
mod appimage_tests {
    use super::appimage_fallback;
    use std::{os::unix::fs::symlink, time::{SystemTime, UNIX_EPOCH}};

    #[test]
    fn fallback_uses_confined_internal_apprun_and_appdir_environment() {
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("romora-appimage-test-{}-{nonce}", std::process::id()))
            .join(".romora-appimage/hash/squashfs-root");
        std::fs::create_dir_all(root.join("usr/bin")).unwrap();
        std::fs::write(root.join("usr/bin/game"), b"runtime").unwrap();
        symlink(root.join("usr/bin/game"), root.join("AppRun")).unwrap();
        let (program, env) = appimage_fallback(&root).unwrap().unwrap();
        assert_eq!(program, root.join("AppRun"));
        assert!(env.iter().any(|(key, value)| key == "APPDIR" && value == &root.to_string_lossy()));
        assert!(env.iter().any(|(key, value)| key == "ARGV0" && value == &root.join("AppRun").to_string_lossy()));
        std::fs::remove_dir_all(root.ancestors().nth(3).unwrap()).unwrap();
    }
}

impl Desktop {
    fn dlss(&self) -> Result<PathBuf, String> {
        let root = self.app.path().app_data_dir().map_err(|e| e.to_string())?.join("shared-runtime/nvidia.dlss");
        tauri::async_runtime::block_on(async move {
            let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(120)).redirect(reqwest::redirect::Policy::none()).build().map_err(|e| e.to_string())?;
            let response = client.get("https://recomplauncher.com/launcher/dlss.json").send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
            let metadata: serde_json::Value = response.json().await.map_err(|e| e.to_string())?;
            let version = metadata["version"].as_str().ok_or("Missing DLSS version")?;
            if version.is_empty() || !version.chars().all(|c| c.is_ascii_digit() || c == '.') { return Err("Invalid DLSS version".into()); }
            let info = metadata["files"].as_array().ok_or("Missing DLSS files")?.iter().find(|f| f["name"] == "nvngx_dlss.dll" && f["os"] == "windows").ok_or("No DLSS runtime")?;
            let url = reqwest::Url::parse(info["url"].as_str().ok_or("Missing DLSS URL")?).map_err(|e| e.to_string())?;
            if url.scheme() != "https" || !matches!(url.host_str(), Some("raw.githubusercontent.com" | "github.com")) || !url.path().starts_with("/NVIDIA/") { return Err("DLSS must come directly from NVIDIA".into()); }
            let size = info["size"].as_u64().filter(|n| *n > 0 && *n < 100 * 1024 * 1024).ok_or("Invalid DLSS size")?;
            let path = root.join(version).join("nvngx_dlss.dll");
            if path.metadata().is_ok_and(|m| m.len() == size) && signed_by_nvidia(&path) { return Ok(path); }
            let mut response = client.get(url).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
                if bytes.len() as u64 + chunk.len() as u64 > size { return Err("DLSS download is larger than advertised".into()); }
                bytes.extend_from_slice(&chunk);
            }
            if bytes.len() as u64 != size { return Err("Incomplete DLSS download".into()); }
            std::fs::create_dir_all(path.parent().ok_or("Invalid DLSS path")?).map_err(|e| e.to_string())?;
            let temporary = path.with_extension("download.dll");
            std::fs::write(&temporary, bytes).map_err(|e| e.to_string())?;
            if !signed_by_nvidia(&temporary) { let _ = std::fs::remove_file(&temporary); return Err("DLSS signature did not verify as NVIDIA Corporation".into()); }
            std::fs::rename(temporary, &path).map_err(|e| e.to_string())?;
            Ok(path)
        })
    }
}

fn signed_by_nvidia(path: &Path) -> bool {
    #[cfg(windows)] {
        let mut command = std::process::Command::new("powershell.exe");
        command.env("ROMORA_DLSS_PATH", path).args(["-NoProfile", "-NonInteractive", "-Command", "$s = Get-AuthenticodeSignature -LiteralPath $env:ROMORA_DLSS_PATH; if ($s.Status -eq 'Valid' -and $s.SignerCertificate.Subject -match 'O=NVIDIA Corporation(,|$)') { 'NVIDIA Corporation' } else { exit 1 }"]);
        output(&mut command).is_some_and(|s| s.trim() == "NVIDIA Corporation")
    }
    #[cfg(not(windows))] {
        output(std::process::Command::new("osslsigncode").args(["verify", "-in"]).arg(path)).is_some_and(|s| s.contains("NVIDIA Corporation"))
    }
}

fn convert(command: recomp::Command) -> super::spec::Command {
    super::spec::Command { program: command.program, args: command.args, cwd: command.cwd, env: command.env.into_iter().collect(), completion: command.completion }
}

fn convert_appimage(command: Option<recomp::Command>) -> Option<super::spec::Command> {
    let mut command = command.map(convert)?;
    let appdir = &command.cwd;
    if appdir.join("AppRun").is_file() {
        command.env.extend(appimage_environment(appdir));
    }
    Some(command)
}

fn appimage_environment(appdir: &Path) -> Vec<(String, String)> {
    let mut env = vec![
        ("APPDIR".into(), appdir.to_string_lossy().into_owned()),
        ("OWD".into(), std::env::current_dir().unwrap_or_default().to_string_lossy().into_owned()),
        ("ARGV0".into(), appdir.join("AppRun").to_string_lossy().into_owned()),
    ];
    let mut libs = Vec::new();
    for relative in ["lib", "lib64", "usr/lib", "usr/lib64", if cfg!(target_arch = "x86_64") { "usr/lib/x86_64-linux-gnu" } else if cfg!(target_arch = "aarch64") { "usr/lib/aarch64-linux-gnu" } else { "usr/lib" }] {
        let path = appdir.join(relative);
        if path.is_dir() { libs.push(path.to_string_lossy().into_owned()); }
    }
    if !libs.is_empty() {
        if let Some(existing) = std::env::var_os("LD_LIBRARY_PATH") { libs.push(existing.to_string_lossy().into_owned()); }
        env.push(("LD_LIBRARY_PATH".into(), libs.join(":")));
    }
    env
}

pub async fn prepare(app: &AppHandle, mut pending: Pending, game: &crate::library::GameFile, manifest: &crate::catalog::Manifest, setup_only: bool) -> Result<Prepared, String> {
    let (app, game_path, save_dir, id, name, port) = (app.clone(), game.path.clone(), game.save_dir.clone(), game.id.clone(), manifest.name.clone(), manifest.id.clone());
    tauri::async_runtime::spawn_blocking(move || {
        if game_path.exists() { pending.setup.paths.values.insert("game".into(), game_path.canonicalize().unwrap_or(game_path).to_string_lossy().into_owned()); }
        else { pending.setup.paths.values.remove("game"); }
        pending.setup.retry_required_options();
        let (gpu, rtx) = gpu();
        let mut host = Desktop { app, id, name, gpu, rtx, setup_only };
        let mut setup = pending.setup;
        pending.saves.block_capture()?;
        let command = setup.configure(&mut host)?;
        let manages_saves = !setup.profile.saves.is_empty() || setup.profile.folders.contains_key("saves");
        let mut fallback_env: Vec<_> = setup.default_environment().into_iter().collect();
        let appimage = appimage_fallback(&setup.paths.install)?;
        if let Some((_, env)) = appimage { fallback_env.extend(env); }
        let saves = setup.save_bridge(&save_dir, &port)?;
        let notes = setup.verifications();
        Ok(Prepared { command: convert_appimage(command), saves, exit_codes: setup.profile.exit_codes, notes, manages_saves, fallback_env })
    }).await.map_err(|e| e.to_string())?
}
