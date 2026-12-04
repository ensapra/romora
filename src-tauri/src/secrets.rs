//! Sign-in secrets (RomM and GitHub tokens), kept out of the plain config files.
//!
//! Desktop builds use the operating system's credential store (Windows Credential Manager,
//! the Secret Service on Linux, the macOS Keychain). Where that is not available (Android,
//! or a Linux desktop without a Secret Service) secrets go to `secrets.json` in the app's
//! private config folder, readable only by the current user.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Where secrets live. One small interface so callers don't care which backend is used.
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Result<Option<String>, String>;
    fn set(&self, key: &str, value: &str) -> Result<(), String>;
    fn delete(&self, key: &str) -> Result<(), String>;
}

/// The best store on this device.
pub fn open(config_dir: &Path) -> Arc<dyn SecretStore> {
    #[cfg(desktop)]
    if let Some(store) = keychain::KeychainStore::probe() {
        return Arc::new(store);
    }
    Arc::new(FileStore::new(config_dir))
}

/// Reads and writes a JSON value under `key`.
pub fn get_json<T: serde::de::DeserializeOwned>(store: &dyn SecretStore, key: &str) -> Option<T> {
    serde_json::from_str(&store.get(key).ok()??).ok()
}

pub fn set_json<T: serde::Serialize>(store: &dyn SecretStore, key: &str, value: &T) -> Result<(), String> {
    store.set(key, &serde_json::to_string(value).map_err(|e| e.to_string())?)
}

// ---------- OS credential store ----------

#[cfg(desktop)]
mod keychain {
    use super::SecretStore;

    const SERVICE: &str = "app.romora";

    pub struct KeychainStore;

    impl KeychainStore {
        /// The credential store, if it answers on this device.
        pub fn probe() -> Option<Self> {
            let entry = keyring::Entry::new(SERVICE, "probe").ok()?;
            match entry.get_password() {
                Ok(_) | Err(keyring::Error::NoEntry) => Some(Self),
                Err(_) => None,
            }
        }

        fn entry(key: &str) -> Result<keyring::Entry, String> {
            keyring::Entry::new(SERVICE, key).map_err(|e| format!("Could not open the system keychain: {e}"))
        }
    }

    impl SecretStore for KeychainStore {
        fn get(&self, key: &str) -> Result<Option<String>, String> {
            match Self::entry(key)?.get_password() {
                Ok(v) => Ok(Some(v)),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(e) => Err(format!("Could not read from the system keychain: {e}")),
            }
        }

        fn set(&self, key: &str, value: &str) -> Result<(), String> {
            Self::entry(key)?
                .set_password(value)
                .map_err(|e| format!("Could not save to the system keychain: {e}"))
        }

        fn delete(&self, key: &str) -> Result<(), String> {
            match Self::entry(key)?.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(format!("Could not remove from the system keychain: {e}")),
            }
        }
    }
}

// ---------- Private file ----------

/// Secrets in one JSON file in the app's private folder, owner-only on Unix.
pub struct FileStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl FileStore {
    pub fn new(dir: &Path) -> Self {
        Self { path: dir.join("secrets.json"), lock: Mutex::new(()) }
    }

    fn read(&self) -> BTreeMap<String, String> {
        std::fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn write(&self, all: &BTreeMap<String, String>) -> Result<(), String> {
        let dir = self.path.parent().ok_or("bad secrets path")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(all).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("json.tmp");
        write_private(&tmp, text.as_bytes())?;
        std::fs::rename(&tmp, &self.path).map_err(|e| e.to_string())
    }
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
        .map_err(|e| e.to_string())?;
    f.write_all(bytes).map_err(|e| e.to_string())
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|e| e.to_string())
}

impl SecretStore for FileStore {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        Ok(self.read().get(key).cloned())
    }

    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut all = self.read();
        all.insert(key.to_string(), value.to_string());
        self.write(&all)
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut all = self.read();
        if all.remove(key).is_some() {
            self.write(&all)?;
        }
        Ok(())
    }
}

/// An in-memory store for tests.
#[cfg(test)]
#[derive(Default)]
pub struct MemoryStore(Mutex<BTreeMap<String, String>>);

#[cfg(test)]
impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(key).cloned())
    }
    fn set(&self, key: &str, value: &str) -> Result<(), String> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    fn delete(&self, key: &str) -> Result<(), String> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_store_round_trips_and_deletes() {
        let dir = std::env::temp_dir().join(format!("romora-secrets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = FileStore::new(&dir);
        assert_eq!(s.get("a").unwrap(), None);
        s.set("a", "1").unwrap();
        s.set("b", "2").unwrap();
        assert_eq!(s.get("a").unwrap().as_deref(), Some("1"));
        s.delete("a").unwrap();
        assert_eq!(s.get("a").unwrap(), None);
        assert_eq!(FileStore::new(&dir).get("b").unwrap().as_deref(), Some("2"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join("secrets.json")).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "only the owner can read secrets.json");
        }
        std::fs::remove_dir_all(dir).ok();
    }
}
