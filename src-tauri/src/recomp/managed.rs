//! Only replace or remove delivery copies that still match bytes Romora wrote itself.
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use sha2::{Digest, Sha256};
use super::paths::{Paths, relative};

pub fn hash(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new(); let mut bytes = [0u8; 65536];
    loop { let n = file.read(&mut bytes).map_err(|e| e.to_string())?; if n == 0 { break; } hash.update(&bytes[..n]); }
    Ok(format!("{:x}", hash.finalize()))
}

pub struct Delivery { root: PathBuf, record: PathBuf, previous: BTreeMap<String, String>, current: BTreeMap<String, String> }
impl Delivery {
    pub fn new(paths: &Paths) -> Result<Self, String> {
        let record = paths.path("{data}/.romora-managed-inputs.json")?;
        let previous = match std::fs::read(&record) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("Invalid input ownership record: {e}"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(e) => return Err(e.to_string()),
        };
        Ok(Self { root: paths.install.clone(), record, previous, current: BTreeMap::new() })
    }
    fn save(&self) -> Result<(), String> {
        let mut records = self.previous.clone(); records.extend(self.current.clone());
        std::fs::write(&self.record, serde_json::to_vec(&records).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }
    pub fn copy(&mut self, source: &Path, destination: &Path) -> Result<(), String> {
        if source.canonicalize().ok() == destination.canonicalize().ok() { return Ok(()); }
        let key = destination.strip_prefix(&self.root).map_err(|_| "Input destination leaves the install")?.to_string_lossy().replace('\\', "/");
        let destination = relative(&self.root, &key)?;
        let wanted = hash(source)?;
        if destination.exists() {
            let actual = hash(&destination)?;
            if actual == wanted {
                if self.previous.contains_key(&key) { self.current.insert(key, actual); }
                return Ok(());
            }
            if self.previous.get(&key) != Some(&actual) { return Err(format!("Setup would replace your file {}; move it aside first", destination.display())); }
        }
        if let Some(parent) = destination.parent() { std::fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let temp = destination.with_extension(format!("romora-input-{}", std::process::id()));
        let mut options = std::fs::OpenOptions::new(); options.create_new(true).write(true);
        #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; options.mode(0o600); }
        let mut out = options.open(&temp).map_err(|e| e.to_string())?;
        let result = (|| {
            std::io::copy(&mut std::fs::File::open(source).map_err(|e| e.to_string())?, &mut out).map_err(|e| e.to_string())?;
            out.flush().map_err(|e| e.to_string())?;
            drop(out);
            std::fs::rename(&temp, &destination).map_err(|e| e.to_string())
        })();
        if result.is_err() { let _ = std::fs::remove_file(&temp); }
        result?;
        self.current.insert(key, wanted);
        self.save()
    }
    pub fn finish(mut self) -> Result<(), String> {
        for (key, expected) in &self.previous {
            if self.current.contains_key(key) { continue; }
            let path = relative(&self.root, key)?;
            if !path.exists() { continue; }
            if hash(&path)? != *expected { return Err(format!("The old setup input {} was changed; Romora kept it", path.display())); }
            std::fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        self.previous = BTreeMap::new(); self.save()
    }
    pub fn owned(&self) -> Vec<PathBuf> { self.previous.keys().chain(self.current.keys()).map(|key| self.root.join(key)).collect() }
    pub fn keep_under(&mut self, directory: &Path) {
        for (key, hash) in &self.previous {
            if self.root.join(key).starts_with(directory) { self.current.insert(key.clone(), hash.clone()); }
        }
    }
}
