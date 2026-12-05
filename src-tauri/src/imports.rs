//! Cancellable ROM imports into a Romora-owned collection. Source files are copied; originals
//! are never modified. SAF selections stay opaque until the Android bridge copies them.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    android_storage,
    library::Library,
    sources::{folder, saf},
};

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Selection {
    DesktopPath {
        path: PathBuf,
    },
    SafFile {
        uri: String,
        name: String,
        #[serde(default)]
        mime_type: Option<String>,
        #[serde(default)]
        size: Option<u64>,
    },
    SafTree {
        uri: String,
        label: String,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgress {
    pub job_id: String,
    pub phase: &'static str,
    pub current: usize,
    pub total: usize,
    pub imported: usize,
    pub skipped: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CollisionPolicy {
    Skip,
    Rename,
}

#[derive(Clone)]
enum CandidateSource {
    File(PathBuf),
    Directory(PathBuf),
    SafFile(String),
    SafGame {
        tree_uri: String,
        game: saf::SafGame,
    },
}

#[derive(Clone)]
struct Candidate {
    name: String,
    platform: String,
    source: CandidateSource,
}

fn jobs() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    static JOBS: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
    JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn emit(
    app: &AppHandle,
    job_id: &str,
    phase: &'static str,
    current: usize,
    total: usize,
    imported: usize,
    skipped: usize,
    error: Option<String>,
) {
    let _ = app.emit(
        "rom-import-progress",
        ImportProgress {
            job_id: job_id.into(),
            phase,
            current,
            total,
            imported,
            skipped,
            error,
        },
    );
}

fn inferred_platform(path: &Path) -> Option<String> {
    let parent = path.parent()?.file_name()?.to_string_lossy();
    crate::platforms::canonical(&parent).map(str::to_string)
}

fn platform_for_file(path: &Path) -> Option<String> {
    inferred_platform(path).or_else(|| {
        let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
        let slug = match ext.as_str() {
            "nes" | "unf" | "unif" => "nes",
            "sfc" | "smc" => "snes",
            "gb" => "gb",
            "gbc" => "gbc",
            "gba" => "gba",
            "nds" => "nds",
            "3ds" | "cia" => "3ds",
            "n64" | "z64" | "v64" => "n64",
            // Disc images cross console boundaries, so ask unless the folder or UI already
            // supplied a console. Treating every ISO/CHD as PS1 imports many games wrongly.
            "cue" | "chd" | "iso" | "pbp" | "cso" => return None,
            "gdi" => "dreamcast",
            "md" | "gen" | "smd" => "genesis",
            "a26" | "a78" => "atari2600",
            _ => return None,
        };
        Some(slug.into())
    })
}

fn candidate_path(path: &Path, platform_override: Option<&str>) -> Result<Candidate, String> {
    if !path.is_file() {
        return Err(format!("{} is not a ROM file", path.display()));
    }
    let platform = platform_override
        .map(str::to_string)
        .or_else(|| platform_for_file(path))
        .ok_or_else(|| {
            format!(
                "Choose a console for {}",
                path.file_name().unwrap_or_default().to_string_lossy()
            )
        })?;
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    Ok(Candidate {
        name,
        platform,
        source: CandidateSource::File(path.to_path_buf()),
    })
}

fn path_candidate(path: &Path, platform_override: Option<&str>) -> Result<Vec<Candidate>, String> {
    if path.is_file() {
        return Ok(vec![candidate_path(path, platform_override)?]);
    }
    if !path.is_dir() {
        return Err(format!("{} is unavailable", path.display()));
    }
    let entries = folder::scan(path);
    if !entries.is_empty() {
        return Ok(entries
            .into_iter()
            .map(|entry| Candidate {
                name: entry.file_name,
                platform: platform_override
                    .map(str::to_string)
                    .unwrap_or(entry.platform),
                source: if entry.is_folder {
                    CandidateSource::Directory(entry.path)
                } else {
                    CandidateSource::File(entry.path)
                },
            })
            .collect());
    }
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let platform = platform_override
        .map(str::to_string)
        .or_else(|| {
            path.parent()
                .and_then(|p| p.file_name())
                .and_then(|s| crate::platforms::canonical(&s.to_string_lossy()).map(str::to_string))
        })
        .ok_or_else(|| format!("Choose a console for the folder {name}"))?;
    Ok(vec![Candidate {
        name,
        platform,
        source: CandidateSource::Directory(path.to_path_buf()),
    }])
}

fn safe_component(value: &str) -> String {
    crate::library::sanitize(value)
}

fn unique_destination(
    root: &Path,
    platform: &str,
    name: &str,
    directory: bool,
    policy: CollisionPolicy,
) -> Result<Option<PathBuf>, String> {
    let dir = root.join(safe_component(platform));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let original = safe_component(name);
    let candidate = |base: &str| {
        let path = Path::new(base);
        if directory {
            dir.join(base)
        } else {
            let ext = path.extension().map(|s| s.to_string_lossy().into_owned());
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            match ext {
                Some(ext) => dir.join(format!("{stem}.{ext}")),
                None => dir.join(base),
            }
        }
    };
    let first = candidate(&original);
    if !first.exists() {
        return Ok(Some(first));
    }
    if matches!(policy, CollisionPolicy::Skip) {
        return Ok(None);
    }
    let path = Path::new(&original);
    let ext = path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    for n in 2..=9999 {
        let changed = format!("{stem} ({n}){ext}");
        let next = candidate(&changed);
        if !next.exists() {
            return Ok(Some(next));
        }
    }
    Err(format!("Too many files named {name}"))
}

fn copy_recursive(source: &Path, destination: &Path, cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled".into());
    }
    if source.is_file() {
        let mut input = std::fs::File::open(source).map_err(|e| format!("Could not open {}: {e}", source.display()))?;
        let mut output = std::fs::File::create(destination).map_err(|e| e.to_string())?;
        let mut buffer = vec![0; 1024 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) { return Err("cancelled".into()); }
            let count = std::io::Read::read(&mut input, &mut buffer).map_err(|e| e.to_string())?;
            if count == 0 { break; }
            std::io::Write::write_all(&mut output, &buffer[..count]).map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    std::fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        if name == "." || name == ".." {
            continue;
        }
        copy_recursive(&entry.path(), &destination.join(name), cancel)?;
    }
    Ok(())
}

fn playlist_references(path: &Path) -> Vec<String> {
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    if !matches!(ext.as_str(), "cue" | "m3u") {
        return Vec::new();
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut refs = Vec::new();
    for line in text.lines() {
        let value = if ext == "m3u" {
            let line = line.trim();
            if line.starts_with('#') { continue; }
            line
        } else {
            let line = line.trim();
            if !line.get(..4).is_some_and(|head| head.eq_ignore_ascii_case("FILE")) {
                continue;
            }
            let remainder = line[4..].trim();
            if let Some(tail) = remainder.strip_prefix('"') {
                tail.split_once('"').map(|(name, _)| name).unwrap_or("")
            } else {
                remainder.split_whitespace().next().unwrap_or("")
            }
        };
        let normalized = value.replace('\\', "/");
        if normalized.starts_with('/') || normalized.contains([':', '\0'])
            || normalized.split('/').any(|part| part == ".." || part == "." || part.is_empty()) {
            continue;
        }
        let name = normalized.to_lowercase();
        if !name.is_empty() && !refs.contains(&name) {
            refs.push(name);
        }
    }
    refs
}

/// Stage selected document files once, then keep cue sheets and m3u playlists together with
/// the selected files they name. Files stay relative to each grouped game after import.
async fn group_file_candidates(
    app: &AppHandle,
    candidates: Vec<Candidate>,
    work: &Path,
    cancel: &AtomicBool,
    job_id: &str,
) -> Result<Vec<Candidate>, String> {
    let mut result = Vec::new();
    let mut files = Vec::new();
    for candidate in candidates {
        let Candidate { name, platform, source } = candidate;
        match source {
            CandidateSource::File(source) => files.push((Candidate { name, platform, source: CandidateSource::File(source.clone()) }, Some(source), None)),
            CandidateSource::SafFile(uri) => files.push((Candidate { name, platform, source: CandidateSource::SafFile(uri.clone()) }, None, Some(uri))),
            other => result.push(Candidate { name, platform, source: other }),
        }
    }
    if files.is_empty() {
        return Ok(result);
    }
    std::fs::create_dir_all(work).map_err(|e| e.to_string())?;
    let staged = work.join("selected");
    std::fs::create_dir_all(&staged).map_err(|e| e.to_string())?;
    let mut by_name = HashMap::<String, Candidate>::new();
    for (candidate, desktop, saf_uri) in files {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let file_name = safe_component(&candidate.name);
        let target = staged.join(&file_name);
        if target.exists() || by_name.contains_key(&file_name.to_lowercase()) {
            return Err(format!("Two selected files are both named {file_name}; import them separately"));
        }
        if let Some(source) = desktop {
            copy_recursive(&source, &target, cancel)?;
        } else if let Some(uri) = saf_uri {
            android_storage::copy_document_cancellable(app, &uri, &target, Some(job_id)).await?;
        }
        by_name.insert(file_name.to_lowercase(), Candidate {
            name: candidate.name,
            platform: candidate.platform,
            source: CandidateSource::File(target),
        });
    }

    let mut playlist_names: Vec<String> = by_name.iter().filter_map(|(name, c)| {
        matches!(Path::new(&c.name).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(), Some("cue" | "m3u"))
            .then_some(name.clone())
    }).collect();
    playlist_names.sort_by_key(|name| !name.ends_with(".m3u"));
    let mut consumed = HashSet::new();
    for root_name in &playlist_names {
        if consumed.contains(root_name) { continue; }
        let mut group = HashMap::<String, (Candidate, String)>::new();
        let root_candidate = by_name.get(root_name).expect("playlist exists");
        group.insert(root_name.clone(), (root_candidate.clone(), root_candidate.name.clone()));
        let mut pending = vec![root_name.clone()];
        while let Some(name) = pending.pop() {
            let Some((candidate, candidate_path)) = group.get(&name).cloned() else { continue };
            if let CandidateSource::File(path) = &candidate.source {
                for linked in playlist_references(path) {
                    let selected = by_name.get(&linked).or_else(|| {
                        let basename = Path::new(&linked).file_name()?.to_string_lossy().to_lowercase();
                        by_name.get(&basename)
                    }).ok_or_else(|| format!("{} references a missing companion ({linked}). Select the game folder so Romora can keep all files together.", candidate.name))?;
                    let selected_key = selected.name.to_lowercase();
                    let is_m3u = Path::new(&candidate.name).extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("m3u"));
                    let relative = if is_m3u {
                        linked.clone()
                    } else {
                        let parent = Path::new(&candidate_path).parent().and_then(Path::to_str).unwrap_or("");
                        if parent.is_empty() { linked.clone() } else { format!("{parent}/{linked}") }
                    };
                    if !group.contains_key(&selected_key) {
                        group.insert(selected_key.clone(), (selected.clone(), relative));
                        pending.push(selected_key);
                    }
                }
            }
        }
        if group.len() < 2 { return Err(format!("{} is missing its companion files. Select the game folder to import it.", root_candidate.name)); }
        let stem = Path::new(&root_candidate.name).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let group_dir = work.join(format!("game-{}", sha1_smol::Sha1::from(root_name.as_str()).digest()));
        for (file, relative) in group.values() {
            let CandidateSource::File(source) = &file.source else { continue };
            let target = group_dir.join(relative);
            if let Some(parent) = target.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
            copy_recursive(source, &target, cancel)?;
            consumed.insert(file.name.to_lowercase());
        }
        result.push(Candidate { name: stem, platform: root_candidate.platform.clone(), source: CandidateSource::Directory(group_dir) });
    }
    for (name, candidate) in by_name {
        if !consumed.contains(&name) {
            result.push(candidate);
        }
    }
    Ok(result)
}

async fn gather(
    selection: Selection,
    override_platform: Option<&str>,
    candidates: &mut Vec<Candidate>,
    app: &AppHandle,
) -> Result<(), String> {
    match selection {
        Selection::DesktopPath { path } => {
            candidates.extend(path_candidate(&path, override_platform)?)
        }
        Selection::SafTree { uri, .. } => {
            let games = saf::scan_tree(app, &uri, "import-scan").await?;
            candidates.extend(games.into_iter().map(|game| {
                Candidate {
                    name: game.file_name.clone(),
                    platform: override_platform
                        .map(str::to_string)
                        .unwrap_or_else(|| game.platform.clone()),
                    source: CandidateSource::SafGame {
                        tree_uri: uri.clone(),
                        game,
                    },
                }
            }));
        }
        Selection::SafFile {
            uri,
            name,
            mime_type: _,
            size: _,
        } => {
            let platform = override_platform
                .map(str::to_string)
                .or_else(|| platform_for_file(Path::new(&name)))
                .ok_or_else(|| format!("Choose a console for {name}"))?;
            candidates.push(Candidate {
                name,
                platform,
                source: CandidateSource::SafFile(uri),
            });
        }
    }
    Ok(())
}

async fn run_import(
    app: AppHandle,
    root: PathBuf,
    job_id: String,
    selections: Vec<Selection>,
    platform: Option<String>,
    policy: CollisionPolicy,
    cancel: Arc<AtomicBool>,
    copy_job_id: String,
) {
    let work = root.join(".romora-import-work").join(sha1_smol::Sha1::from(job_id.as_str()).digest().to_string());
    let mut summary = (0usize, 0usize, 0usize, 0usize);
    let result = async {
        let mut candidates = Vec::new();
        for selection in selections {
            gather(selection, platform.as_deref(), &mut candidates, &app).await?;
        }
        candidates = group_file_candidates(&app, candidates, &work, &cancel, &copy_job_id).await?;
        if candidates.is_empty() {
            return Err("No ROM games were found in the selected items".to_string());
        }
        let total = candidates.len();
        summary = (0, total, 0, 0);
        emit(&app, &job_id, "scanning", 0, total, 0, 0, None);
        let mut imported = 0;
        let mut skipped = 0;
        let mut source_registered = false;
        for (index, candidate) in candidates.into_iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                emit(
                    &app,
                    &job_id,
                    "cancelled",
                    index,
                    total,
                    imported,
                    skipped,
                    None,
                );
                return Ok::<(), String>(());
            }
            emit(
                &app, &job_id, "copying", index, total, imported, skipped, None,
            );
            let is_dir = matches!(
                candidate.source,
                CandidateSource::Directory(_)
                    | CandidateSource::SafGame {
                        game: saf::SafGame {
                            is_folder: true,
                            ..
                        },
                        ..
                    }
            );
            let Some(destination) =
                unique_destination(&root, &candidate.platform, &candidate.name, is_dir, policy)?
            else {
                skipped += 1;
                summary = (index + 1, total, imported, skipped);
                continue;
            };
            let copied = match &candidate.source {
                CandidateSource::File(path) | CandidateSource::Directory(path) => {
                    copy_recursive(path, &destination, &cancel)
                }
                CandidateSource::SafFile(uri) => {
                    android_storage::copy_document_cancellable(&app, uri, &destination, Some(&copy_job_id))
                        .await
                        .map(|_| ())
                }
                CandidateSource::SafGame { tree_uri, game } => {
                    saf::stage_game_cancellable(&app, tree_uri, game, &destination, Some(&copy_job_id))
                        .await
                        .map(|_| ())
                }
            };
            if let Err(error) = copied {
                if destination.is_dir() {
                    let _ = std::fs::remove_dir_all(&destination);
                } else {
                    let _ = std::fs::remove_file(&destination);
                }
                if error == "cancelled" || cancel.load(Ordering::Relaxed) {
                    emit(
                        &app,
                        &job_id,
                        "cancelled",
                        index,
                        total,
                        imported,
                        skipped,
                        None,
                    );
                    return Ok(());
                }
                return Err(error);
            }
            imported += 1;
            summary = (index + 1, total, imported, skipped);
            if !source_registered {
                let lib = app.state::<Library>();
                if let Err(error) = crate::library::register_imported_folder_source(&lib, root.clone(), Some("Imported games".into())) {
                    if destination.is_dir() { let _ = std::fs::remove_dir_all(&destination); } else { let _ = std::fs::remove_file(&destination); }
                    imported -= 1;
                    return Err(error);
                }
                source_registered = true;
            }
        }
        emit(
            &app, &job_id, "finished", total, total, imported, skipped, None,
        );
        Ok(())
    }
    .await;
    let _ = std::fs::remove_dir_all(&work);
    if let Err(error) = result {
        if error == "cancelled" || cancel.load(Ordering::Relaxed) {
            emit(&app, &job_id, "cancelled", summary.0, summary.1, summary.2, summary.3, None);
        } else {
            emit(&app, &job_id, "failed", summary.0, summary.1, summary.2, summary.3, Some(error));
        }
    }
}

/// Starts copying selected ROMs into the managed imported-games source.
#[tauri::command]
pub async fn import_roms(
    app: AppHandle,
    lib: State<'_, Library>,
    items: Vec<Selection>,
    platform: Option<String>,
    collision_policy: String,
    job_id: String,
) -> Result<(), String> {
    if job_id.trim().is_empty() || job_id.len() > 128 {
        return Err("Invalid import job id".into());
    }
    let policy = match collision_policy.as_str() {
        "skip" => CollisionPolicy::Skip,
        "keep_both" | "rename" => CollisionPolicy::Rename,
        _ => return Err("Choose skip or keep_both for duplicate games".into()),
    };
    let root = if cfg!(target_os = "android") {
        android_storage::managed_root(&app)
            .await?
            .join("imported-games")
    } else {
        lib.imported_games_root()
    };
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let mut active = jobs().lock().unwrap();
    if active.contains_key(&job_id) {
        return Err("An import with this id is already running".into());
    }
    let cancel = Arc::new(AtomicBool::new(false));
    active.insert(job_id.clone(), cancel.clone());
    drop(active);
    tauri::async_runtime::spawn(async move {
        run_import(app, root, job_id.clone(), items, platform, policy, cancel, job_id.clone()).await;
        jobs().lock().unwrap().remove(&job_id);
    });
    Ok(())
}

#[tauri::command]
pub fn cancel_import(app: AppHandle, job_id: String) {
    if let Some(cancel) = jobs().lock().unwrap().get(&job_id) {
        cancel.store(true, Ordering::Relaxed);
    }
    android_storage::cancel_copy(&app, &job_id);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_detection_uses_console_directory_then_rom_extension() {
        assert_eq!(
            platform_for_file(Path::new("/games/PlayStation/Disc.cue")).as_deref(),
            Some("psx")
        );
        assert_eq!(
            platform_for_file(Path::new("/tmp/Mario.sfc")).as_deref(),
            Some("snes")
        );
        assert_eq!(platform_for_file(Path::new("/tmp/mystery.bin")), None);
    }

    #[test]
    fn duplicate_names_skip_or_get_a_non_overwriting_suffix() {
        let root = std::env::temp_dir().join(format!("romora-import-names-{}", std::process::id()));
        std::fs::create_dir_all(root.join("snes")).unwrap();
        std::fs::write(root.join("snes/Mario.sfc"), b"original").unwrap();
        assert!(
            unique_destination(&root, "snes", "Mario.sfc", false, CollisionPolicy::Skip)
                .unwrap()
                .is_none()
        );
        let renamed =
            unique_destination(&root, "snes", "Mario.sfc", false, CollisionPolicy::Rename)
                .unwrap()
                .unwrap();
        assert_eq!(renamed.file_name().unwrap(), "Mario (2).sfc");
        assert_eq!(
            std::fs::read(root.join("snes/Mario.sfc")).unwrap(),
            b"original"
        );
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn desktop_source_copy_is_non_destructive_and_keeps_companion_relative_names() {
        let temp = std::env::temp_dir().join(format!("romora-import-copy-{}", std::process::id()));
        let original = temp.join("original/Final Fantasy VII");
        let imported = temp.join("managed/psx/Final Fantasy VII");
        std::fs::create_dir_all(&original).unwrap();
        std::fs::write(original.join("disc.cue"), "FILE \"disc.bin\" BINARY").unwrap();
        std::fs::write(original.join("disc.bin"), b"disc data").unwrap();
        copy_recursive(&original, &imported, &AtomicBool::new(false)).unwrap();
        assert!(imported.join("disc.cue").is_file());
        assert!(imported.join("disc.bin").is_file());
        assert!(original.join("disc.bin").is_file());
        std::fs::remove_dir_all(temp).ok();
    }

    #[test]
    fn cue_and_m3u_references_find_selected_companion_files_case_insensitively() {
        let temp = std::env::temp_dir().join(format!("romora-import-playlist-{}", std::process::id()));
        std::fs::create_dir_all(&temp).unwrap();
        let cue = temp.join("disc.cue");
        let m3u = temp.join("game.m3u");
        std::fs::write(&cue, "FILE \"DISC.BIN\" BINARY\nTRACK 01 MODE1/2352").unwrap();
        std::fs::write(&m3u, "disc.cue\nDISC 2.cue\n").unwrap();
        assert_eq!(playlist_references(&cue), vec!["disc.bin"]);
        assert_eq!(playlist_references(&m3u), vec!["disc.cue", "disc 2.cue"]);
        std::fs::remove_dir_all(temp).ok();
    }
}
