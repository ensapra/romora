//! Getting an Addon's files: from the copies built into the app (the default Addons), from
//! an address (its `addon.json`, or a repository holding one), or from a file on this device
//! (`addon.json` in its folder, or a `.zip` of the folder). Every file must be listed in
//! `addon.json` with its SHA-256, and nothing is put in place until all of them check out.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::manifest::{self, Manifest};

/// An Addon read and checked, not installed yet.
#[derive(Debug, Clone)]
pub struct Package {
    pub manifest: Manifest,
    pub files: BTreeMap<String, Vec<u8>>,
    /// Where it came from, kept to update it later when it names no `update` address.
    pub origin: String,
}

/// The default Addons built into the app, from the repository's `addons/` folder.
pub fn bundled() -> Vec<Package> {
    bundled_checked()
        .into_iter()
        .filter_map(|(id, r)| r.map_err(|e| log::error!("Built-in Addon {id}: {e}")).ok())
        .collect()
}

fn bundled_checked() -> Vec<(String, Result<Package, String>)> {
    let mut by_addon: BTreeMap<&str, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
    for (path, bytes) in BUNDLED {
        if let Some((addon, file)) = path.split_once('/') {
            by_addon.entry(addon).or_default().insert(file.to_string(), bytes.to_vec());
        }
    }
    by_addon
        .into_iter()
        .filter_map(|(id, mut files)| {
            let text = files.remove(manifest::FILE)?;
            let pkg = Manifest::parse(&String::from_utf8_lossy(&text)).and_then(|m| {
                let pkg = Package { manifest: m, files, origin: format!("built-in:{id}") };
                check(&pkg).map(|_| pkg)
            });
            Some((id.to_string(), pkg))
        })
        .collect()
}

/// `addons/<id>/<file>` of the repository, listed by build.rs.
const BUNDLED: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/addon_files.rs"));

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Every listed file is there and matches, scripts compile, and nothing else is there.
pub fn check(pkg: &Package) -> Result<(), String> {
    let total: usize = pkg.files.values().map(Vec::len).sum();
    if total as u64 > manifest::MAX_ADDON_BYTES {
        return Err("is larger than 16 MB".into());
    }
    for (path, want) in &pkg.manifest.files {
        let bytes = pkg.files.get(path).ok_or_else(|| format!("{path} is missing"))?;
        if !sha256(bytes).eq_ignore_ascii_case(want) {
            return Err(format!("{path} doesn't match its SHA-256 in addon.json"));
        }
        if path.ends_with(".rhai") {
            super::script::check(&String::from_utf8_lossy(bytes)).map_err(|e| format!("{path}: {e}"))?;
        }
    }
    if let Some(extra) = pkg.files.keys().find(|f| !pkg.manifest.files.contains_key(*f)) {
        return Err(format!("{extra} is not listed in addon.json"));
    }
    Ok(())
}

/// Where an address points: an `addon.json` itself, or a GitHub repository (`owner/repo`,
/// `owner/repo/path/to/folder`, or its github.com address) holding one.
pub fn manifest_url(from: &str) -> Result<String, String> {
    let from = from.trim();
    if from.starts_with("https://") {
        let u = manifest::https(from)?;
        if from.ends_with(".json") {
            return Ok(u.to_string());
        }
        if u.host_str() == Some("github.com") {
            let parts: Vec<&str> = u.path().trim_matches('/').split('/').collect();
            return match parts.as_slice() {
                [o, r] => Ok(format!("https://raw.githubusercontent.com/{o}/{r}/HEAD/{}", manifest::FILE)),
                [o, r, "tree", branch, rest @ ..] => Ok(format!("https://raw.githubusercontent.com/{o}/{r}/{branch}/{}{}", rest.iter().map(|p| format!("{p}/")).collect::<String>(), manifest::FILE)),
                _ => Err("Use the repository's address, a folder in it, or its addon.json".into()),
            };
        }
        return Ok(format!("{}/{}", from.trim_end_matches('/'), manifest::FILE));
    }
    let parts: Vec<&str> = from.trim_matches('/').split('/').collect();
    let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && s != "..";
    if parts.len() >= 2 && parts.iter().all(|p| plain(p)) {
        return Ok(format!("https://raw.githubusercontent.com/{}/HEAD/{}{}", parts[..2].join("/"), parts[2..].iter().map(|p| format!("{p}/")).collect::<String>(), manifest::FILE));
    }
    Err("Give an https address, an owner/repo, or a file on this device".into())
}

async fn get(url: &str) -> Result<Vec<u8>, String> {
    let u = manifest::https(url)?;
    let r = crate::http::client().get(u).send().await.map_err(|e| format!("Could not reach {url}: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("{url} answered {}", r.status()));
    }
    if r.content_length().is_some_and(|n| n > manifest::MAX_ADDON_BYTES) {
        return Err(format!("{url} is too large"));
    }
    let b = r.bytes().await.map_err(|e| e.to_string())?;
    if b.len() as u64 > manifest::MAX_ADDON_BYTES {
        return Err(format!("{url} is too large"));
    }
    Ok(b.to_vec())
}

/// Reads an Addon from an address: its `addon.json`, then each listed file beside it.
pub async fn from_url(from: &str) -> Result<Package, String> {
    let url = manifest_url(from)?;
    let text = get(&url).await?;
    let m = Manifest::parse(&String::from_utf8_lossy(&text))?;
    let base = url.rsplit_once('/').map(|(b, _)| b.to_string()).ok_or("bad address")?;
    let mut files = BTreeMap::new();
    for path in m.files.keys() {
        files.insert(path.clone(), get(&format!("{base}/{path}")).await?);
    }
    let pkg = Package { manifest: m, files, origin: url };
    check(&pkg)?;
    Ok(pkg)
}

/// Reads an Addon from this device: an `addon.json` (with its files beside it), a folder
/// holding one, or a `.zip` of such a folder.
pub fn from_file(path: &Path) -> Result<Package, String> {
    let origin = path.to_string_lossy().into_owned();
    let is_zip = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    let (m, files) = if is_zip {
        read_zip(path)?
    } else {
        let dir = if path.is_dir() { path.to_path_buf() } else { path.parent().map(Path::to_path_buf).unwrap_or_default() };
        let text = std::fs::read_to_string(dir.join(manifest::FILE)).map_err(|e| format!("No addon.json there: {e}"))?;
        let m = Manifest::parse(&text)?;
        let mut files = BTreeMap::new();
        for p in m.files.keys() {
            let bytes = std::fs::read(dir.join(p)).map_err(|e| format!("{p}: {e}"))?;
            files.insert(p.clone(), bytes);
        }
        (m, files)
    };
    let pkg = Package { manifest: m, files, origin };
    check(&pkg)?;
    Ok(pkg)
}

fn read_zip(path: &Path) -> Result<(Manifest, BTreeMap<String, Vec<u8>>), String> {
    use std::io::Read;
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| format!("Not a zip: {e}"))?;
    let mut all = BTreeMap::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(name) = f.enclosed_name().map(|p| p.to_string_lossy().replace('\\', "/")) else { continue };
        if !f.is_file() {
            continue;
        }
        total += f.size();
        if total > manifest::MAX_ADDON_BYTES {
            return Err("unpacks to more than 16 MB".into());
        }
        let mut b = Vec::new();
        (&mut f).take(manifest::MAX_ADDON_BYTES).read_to_end(&mut b).map_err(|e| e.to_string())?;
        all.insert(name, b);
    }
    // The zip may hold the folder itself or its contents.
    let prefix = all
        .keys()
        .find(|k| k.rsplit('/').next() == Some(manifest::FILE) && k.matches('/').count() <= 1)
        .map(|k| k.trim_end_matches(manifest::FILE).to_string())
        .ok_or("The zip has no addon.json")?;
    let text = all.remove(&format!("{prefix}{}", manifest::FILE)).unwrap_or_default();
    let m = Manifest::parse(&String::from_utf8_lossy(&text))?;
    let files = all
        .into_iter()
        .filter_map(|(k, v)| k.strip_prefix(&prefix).map(|k| (k.to_string(), v)))
        .filter(|(k, _)| m.files.contains_key(k))
        .collect();
    Ok((m, files))
}

/// Writes the package as `<root>/<id>/`, through a staging folder; the old folder is kept as
/// `.<id>.previous` until the new one has proven itself (`commit`), or restored (`rollback`).
pub fn put(root: &Path, pkg: &Package) -> Result<PathBuf, String> {
    let id = &pkg.manifest.id;
    let dir = root.join(id);
    let staging = root.join(format!(".{id}.new"));
    let previous = root.join(format!(".{id}.previous"));
    std::fs::remove_dir_all(&staging).ok();
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let text = serde_json::to_vec_pretty(&pkg.manifest).map_err(|e| e.to_string())?;
    std::fs::write(staging.join(manifest::FILE), text).map_err(|e| e.to_string())?;
    for (path, bytes) in &pkg.files {
        let to = staging.join(path);
        if let Some(d) = to.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        std::fs::write(&to, bytes).map_err(|e| e.to_string())?;
    }
    std::fs::write(staging.join(ORIGIN), &pkg.origin).ok();
    std::fs::remove_dir_all(&previous).ok();
    if dir.exists() {
        std::fs::rename(&dir, &previous).map_err(|e| e.to_string())?;
    }
    if let Err(e) = std::fs::rename(&staging, &dir) {
        std::fs::rename(&previous, &dir).ok();
        return Err(e.to_string());
    }
    Ok(dir)
}

/// The new version works: the kept copy of the old one goes.
pub fn commit(root: &Path, id: &str) {
    // The version before stays as the one to roll back to by hand.
    let (previous, before) = (root.join(format!(".{id}.previous")), before_dir(root, id));
    if previous.is_dir() {
        std::fs::remove_dir_all(&before).ok();
        std::fs::rename(&previous, &before).ok();
    }
}

fn before_dir(root: &Path, id: &str) -> PathBuf {
    root.join(format!(".{id}.before"))
}

/// The version an Addon had before its last update, if it is kept.
pub fn before(root: &Path, id: &str) -> Option<Package> {
    load(&before_dir(root, id)).ok()
}

/// Puts the version before the last update back; the newer one becomes the one to go back to.
pub fn restore_before(root: &Path, id: &str) -> Result<Package, String> {
    let (dir, before, swap) = (root.join(id), before_dir(root, id), root.join(format!(".{id}.swap")));
    let pkg = load(&before).map_err(|_| "There is no earlier version to go back to".to_string())?;
    std::fs::remove_dir_all(&swap).ok();
    std::fs::rename(&dir, &swap).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::rename(&before, &dir) {
        std::fs::rename(&swap, &dir).ok();
        return Err(e.to_string());
    }
    std::fs::rename(&swap, &before).ok();
    Ok(pkg)
}

/// The new version failed: the old one goes back. Returns whether there was one.
pub fn rollback(root: &Path, id: &str) -> bool {
    let previous = root.join(format!(".{id}.previous"));
    if !previous.is_dir() {
        return false;
    }
    let dir = root.join(id);
    std::fs::remove_dir_all(&dir).ok();
    std::fs::rename(&previous, &dir).is_ok()
}

/// Kept in the Addon's folder: where it was installed from.
pub const ORIGIN: &str = ".origin";

/// Reads an installed Addon's folder back.
pub fn load(dir: &Path) -> Result<Package, String> {
    let text = std::fs::read_to_string(dir.join(manifest::FILE)).map_err(|e| e.to_string())?;
    let m = Manifest::parse(&text)?;
    let mut files = BTreeMap::new();
    for p in m.files.keys() {
        files.insert(p.clone(), std::fs::read(dir.join(p)).map_err(|e| format!("{p}: {e}"))?);
    }
    let origin = std::fs::read_to_string(dir.join(ORIGIN)).unwrap_or_default();
    let pkg = Package { manifest: m, files, origin };
    check(&pkg)?;
    Ok(pkg)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A package with the given files, its manifest listing them with their checksums.
    pub fn package(mut m: serde_json::Value, files: &[(&str, &str)]) -> Package {
        let mut listed = serde_json::Map::new();
        for (p, t) in files {
            listed.insert(p.to_string(), sha256(t.as_bytes()).into());
        }
        m["files"] = listed.into();
        let manifest = Manifest::parse(&m.to_string()).unwrap();
        Package { manifest, files: files.iter().map(|(p, t)| (p.to_string(), t.as_bytes().to_vec())).collect(), origin: "test".into() }
    }

    fn demo(version: &str, script: &str) -> Package {
        package(
            serde_json::json!({ "api": 1, "id": "demo", "name": "Demo", "version": version, "capabilities": ["catalog"],
                "catalog": { "data": "entries.json", "script": "catalog.rhai" } }),
            &[("entries.json", "[]"), ("catalog.rhai", script)],
        )
    }

    #[test]
    fn addresses() {
        assert_eq!(manifest_url("ensapra/romora/addons/quiver").unwrap(), "https://raw.githubusercontent.com/ensapra/romora/HEAD/addons/quiver/addon.json");
        assert_eq!(manifest_url("https://github.com/o/r").unwrap(), "https://raw.githubusercontent.com/o/r/HEAD/addon.json");
        assert_eq!(manifest_url("https://github.com/o/r/tree/main/a/b").unwrap(), "https://raw.githubusercontent.com/o/r/main/a/b/addon.json");
        assert_eq!(manifest_url("https://x.org/my/addon.json").unwrap(), "https://x.org/my/addon.json");
        assert!(manifest_url("http://x.org/addon.json").is_err());
        assert!(manifest_url("../etc").is_err());
    }

    #[test]
    fn refuses_changed_missing_extra_and_broken_files() {
        let mut p = demo("1.0.0", "fn catalog(r, c) { r.data }");
        assert!(check(&p).is_ok());
        p.files.insert("entries.json".into(), b"[1]".to_vec());
        assert!(check(&p).unwrap_err().contains("SHA-256"));
        let mut p = demo("1.0.0", "fn catalog(r, c) { r.data }");
        p.files.remove("entries.json");
        assert!(check(&p).unwrap_err().contains("missing"));
        let mut p = demo("1.0.0", "fn catalog(r, c) { r.data }");
        p.files.insert("evil.sh".into(), b"x".to_vec());
        assert!(check(&p).unwrap_err().contains("not listed"));
        assert!(check(&demo("1.0.0", "fn catalog( {")).is_err());
    }

    #[test]
    fn puts_in_place_and_rolls_back() {
        let root = std::env::temp_dir().join(format!("romora-addon-put-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let v1 = demo("1.0.0", "fn catalog(r, c) { r.data }");
        let dir = put(&root, &v1).unwrap();
        assert_eq!(load(&dir).unwrap().manifest.version, "1.0.0");
        commit(&root, "demo");
        put(&root, &demo("2.0.0", "fn catalog(r, c) { [] }")).unwrap();
        assert_eq!(load(&dir).unwrap().manifest.version, "2.0.0");
        assert!(rollback(&root, "demo"));
        assert_eq!(load(&dir).unwrap().manifest.version, "1.0.0");
        assert!(!rollback(&root, "demo"), "only one step back");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn reads_a_zip_of_the_folder() {
        let p = demo("1.0.0", "fn catalog(r, c) { r.data }");
        let path = std::env::temp_dir().join(format!("romora-addon-{}.zip", std::process::id()));
        {
            let f = std::fs::File::create(&path).unwrap();
            let mut w = zip::ZipWriter::new(f);
            let o = zip::write::SimpleFileOptions::default();
            w.start_file("demo/addon.json", o).unwrap();
            std::io::Write::write_all(&mut w, serde_json::to_string(&p.manifest).unwrap().as_bytes()).unwrap();
            for (k, v) in &p.files {
                w.start_file(format!("demo/{k}"), o).unwrap();
                std::io::Write::write_all(&mut w, v).unwrap();
            }
            w.finish().unwrap();
        }
        let read = from_file(&path).unwrap();
        assert_eq!(read.manifest.id, "demo");
        assert_eq!(read.files.len(), 2);
        std::fs::remove_file(path).ok();
    }

    #[test]
    fn an_update_can_be_rolled_back_by_hand() {
        let root = std::env::temp_dir().join(format!("romora-addon-rollback-{}", std::process::id()));
        std::fs::remove_dir_all(&root).ok();
        let v1 = bundled().into_iter().find(|p| p.manifest.id == "es-de").unwrap();
        put(&root, &v1).unwrap();
        commit(&root, "es-de");
        assert!(before(&root, "es-de").is_none(), "nothing before the first install");
        let mut v2 = v1.clone();
        v2.manifest.version = "9.0.0".into();
        put(&root, &v2).unwrap();
        commit(&root, "es-de");
        assert_eq!(before(&root, "es-de").unwrap().manifest.version, v1.manifest.version);
        let back = restore_before(&root, "es-de").unwrap();
        assert_eq!(back.manifest.version, v1.manifest.version);
        assert_eq!(load(&root.join("es-de")).unwrap().manifest.version, v1.manifest.version);
        assert_eq!(before(&root, "es-de").unwrap().manifest.version, "9.0.0");
        std::fs::remove_dir_all(root).ok();
    }

    #[test]
    fn built_in_addons_are_valid() {
        for (id, r) in bundled_checked() {
            assert!(r.is_ok(), "{id}: {}", r.err().unwrap_or_default());
        }
        let all = bundled();
        let ids: Vec<&str> = all.iter().map(|p| p.manifest.id.as_str()).collect();
        for want in ["emulator-setup", "es-de", "libretro-firmware", "obtainium-emulators", "quiver", "recomplauncher", "romora-emulators", "scoop-emulators"] {
            assert!(ids.contains(&want), "{want} missing from {ids:?}");
        }
    }
}
