//! Where the library comes from, stored as JSON in the app's config folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::settings::Settings;
use crate::storage::Place;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RommAuth {
    pub url: String,
    pub username: String,
    /// Tokens live in the secret store (see `secrets.rs`), never in `config.json`. They are
    /// still read here so a config written by an older version can be migrated.
    #[serde(default, skip_serializing)]
    pub access_token: String,
    #[serde(default, skip_serializing)]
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

/// Where saves are kept: only in the saves folder, or also synced with RomM.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveTarget {
    Folder,
    #[default]
    Romm,
}

/// Where BIOS, firmware and key files come from: only the BIOS folder, or also fetched
/// from RomM's firmware into it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BiosSource {
    Folder,
    #[default]
    Romm,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    pub source: Option<LibrarySource>,
    /// Older setting for where downloaded ROMs go; `folders` wins when both are set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_dir: Option<PathBuf>,
    /// Locations the player moved away from their defaults.
    #[serde(default)]
    pub folders: BTreeMap<Place, PathBuf>,
    #[serde(default)]
    pub save_target: SaveTarget,
    #[serde(default)]
    pub bios_source: BiosSource,
    /// RomM sign-in used for saves when games come from a folder. With a RomM game source,
    /// that source's sign-in is used instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub romm: Option<RommAuth>,
    /// Choices that change how Romora picks and syncs things.
    #[serde(default)]
    pub settings: Settings,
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
            folders: BTreeMap::from([(Place::Saves, PathBuf::from("/saves"))]),
            ..Default::default()
        };
        cfg.save(&dir).unwrap();
        let back = AppConfig::load(&dir);
        assert!(matches!(back.source, Some(LibrarySource::Local { .. })));
        assert_eq!(back.folders.get(&Place::Saves), Some(&PathBuf::from("/saves")));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn tokens_are_never_written() {
        let auth = RommAuth {
            url: "https://romm".into(),
            username: "pau".into(),
            access_token: "secret-a".into(),
            refresh_token: "secret-r".into(),
            access_expires_at: 1,
        };
        let cfg = AppConfig { source: Some(LibrarySource::Romm(auth)), ..Default::default() };
        let text = serde_json::to_string(&cfg).unwrap();
        assert!(!text.contains("secret-"), "{text}");
        // Older configs with tokens still load, so they can be migrated.
        let old = r#"{"source":{"kind":"romm","url":"u","username":"n","access_token":"a","refresh_token":"r","access_expires_at":1}}"#;
        let back: AppConfig = serde_json::from_str(old).unwrap();
        assert!(matches!(back.source, Some(LibrarySource::Romm(ref a)) if a.refresh_token == "r"));
    }

    #[test]
    fn missing_file_is_default() {
        let cfg = AppConfig::load(Path::new("/definitely/not/here"));
        assert!(cfg.source.is_none());
    }
}
