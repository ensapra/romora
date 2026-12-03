//! Where the library comes from, stored as JSON in the app's config folder.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RommAuth {
    pub url: String,
    pub username: String,
    pub access_token: String,
    pub refresh_token: String,
    /// Unix seconds when `access_token` stops working.
    pub access_expires_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LibrarySource {
    Romm(RommAuth),
    Local { path: PathBuf },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    pub source: Option<LibrarySource>,
    /// Where downloaded ROMs go. Defaults to `<app data>/roms`.
    pub download_dir: Option<PathBuf>,
}

impl AppConfig {
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join("config.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, dir: &Path) -> Result<(), String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        // Write then rename, so a crash never leaves a half-written config.
        let tmp = dir.join("config.json.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, dir.join("config.json")).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips() {
        let dir = std::env::temp_dir().join(format!("romora-config-test-{}", std::process::id()));
        let cfg = AppConfig {
            source: Some(LibrarySource::Local { path: "/games".into() }),
            download_dir: None,
        };
        cfg.save(&dir).unwrap();
        let back = AppConfig::load(&dir);
        assert!(matches!(back.source, Some(LibrarySource::Local { .. })));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn missing_file_is_default() {
        let cfg = AppConfig::load(Path::new("/definitely/not/here"));
        assert!(cfg.source.is_none());
    }
}
