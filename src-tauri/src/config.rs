//! Where the library comes from, stored as JSON in the app's config folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::settings::Settings;
use crate::settings::ArtworkSource;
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
    /// Set when `access_token` is a RomM client token (an API token that never expires) that
    /// Romora created at sign-in: its id on the server, so it can be revoked when replaced.
    #[serde(default, skip_serializing)]
    pub client_token_id: Option<i64>,
    /// The short-lived access token of the sign-in that created the client token. Kept in
    /// memory only, just long enough to revoke the client token this sign-in replaces (older
    /// RomM servers don't let a client token revoke itself).
    #[serde(skip)]
    pub sign_in_token: Option<String>,
}

impl RommAuth {
    /// Prefix RomM gives client tokens; OAuth access tokens are JWTs.
    const CLIENT_TOKEN_PREFIX: &'static str = "rmm_";

    /// True when this sign-in uses a RomM client token, which never needs refreshing.
    pub fn is_client_token(&self) -> bool {
        self.access_token.starts_with(Self::CLIENT_TOKEN_PREFIX)
    }

    /// True when there is something to sign in with: a client token or a refresh token.
    pub fn signed_in(&self) -> bool {
        self.is_client_token() || !self.refresh_token.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LibrarySource {
    Romm(RommAuth),
    Local { path: PathBuf },
    /// The primary RomM library's downloads, available while disconnected.
    Downloaded { path: PathBuf },
    /// Android Storage Access Framework tree; `uri` is opaque and never treated as a path.
    SafFolder { uri: String, label: String },
}

/// One configured library provider. `id` never changes after it is written to config and
/// is used to namespace games, covers, downloads and save folders.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceConfig {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub source: LibrarySource,
    /// The migrated source keeps its pre-multi-source game IDs for compatibility.
    #[serde(default)]
    pub legacy_ids: bool,
}

/// Legacy preference retained for compatibility. Saves always use the local folder;
/// the shared RomM connection enables uploads independently of this value.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveTarget {
    #[default]
    Folder,
    Romm,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    /// The first game source, chosen in Welcome. Its games keep their plain ids
    /// (`romm:<n>`, `local:<path>`) and it is the one RomM save sync uses.
    pub source: Option<LibrarySource>,
    /// Sources added after the first one. Their game ids carry the source id
    /// (`source:<id>:romm:<n>`). An unavailable source is kept, never dropped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<SourceConfig>,
    /// Older setting for where downloaded ROMs go; `folders` wins when both are set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_dir: Option<PathBuf>,
    /// Locations the player moved away from their defaults.
    #[serde(default)]
    pub folders: BTreeMap<Place, PathBuf>,
    #[serde(default)]
    pub save_target: SaveTarget,
    /// RomM sign-in used for saves when games come from a folder. With a RomM game source,
    /// that source's sign-in is used instead.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub romm: Option<RommAuth>,
    /// Choices that change how Romora picks and syncs things.
    #[serde(default)]
    pub settings: Settings,
    /// Per-game artwork provider pins, keyed by stable game id.
    #[serde(default)]
    pub artwork_choices: BTreeMap<String, ArtworkSource>,
}

impl AppConfig {
    pub fn load(dir: &Path) -> Self {
        std::fs::read_to_string(dir.join("config.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// The id the first source goes by in [`AppConfig::all_sources`].
    pub const PRIMARY: &'static str = "legacy";

    /// Every game source: the first one (as id `legacy`, plain game ids), then the added ones.
    pub fn all_sources(&self) -> Vec<SourceConfig> {
        let primary = self.source.clone().map(|source| SourceConfig {
            id: Self::PRIMARY.into(),
            name: match &source {
                LibrarySource::Local { path } => path.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_else(|| "Games folder".into()),
                LibrarySource::Downloaded { .. } => "Downloaded games".into(),
                LibrarySource::Romm(auth) => auth.url.clone(),
                LibrarySource::SafFolder { label, .. } => label.clone(),
            },
            source,
            legacy_ids: true,
        });
        primary.into_iter().chain(self.sources.iter().cloned()).collect()
    }

    /// Forgets a source. Its files, downloads and saves stay where they are.
    pub fn remove_source(&mut self, id: &str) -> bool {
        if id == Self::PRIMARY {
            return self.source.take().is_some();
        }
        let before = self.sources.len();
        self.sources.retain(|source| source.id != id);
        before != self.sources.len()
    }

    /// Consolidates older independent connections without deleting downloaded files.
    pub fn single_romm(&mut self, downloads: &Path) {
        if matches!(self.source, Some(LibrarySource::Romm(_))) {
            self.romm = None;
        }
        for source in &mut self.sources {
            if let LibrarySource::Romm(auth) = &source.source {
                if self.romm.is_none() && !matches!(self.source, Some(LibrarySource::Romm(_))) {
                    self.romm = Some(auth.clone());
                }
                source.source = LibrarySource::Downloaded { path: downloads.join("sources").join(crate::library::sanitize(&source.id)) };
            }
        }
        // The folder is always the primary save destination. A sign-in adds sync.
        self.save_target = SaveTarget::Folder;
    }

    pub fn disconnect_romm(&mut self, downloads: PathBuf) {
        if matches!(self.source, Some(LibrarySource::Romm(_))) {
            self.source = Some(LibrarySource::Downloaded { path: downloads.clone() });
        }
        self.romm = None;
        for source in &mut self.sources {
            if matches!(source.source, LibrarySource::Romm(_)) {
                source.source = LibrarySource::Downloaded { path: downloads.join("sources").join(crate::library::sanitize(&source.id)) };
            }
        }
        self.save_target = SaveTarget::Folder;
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
        let all = back.all_sources();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, AppConfig::PRIMARY);
        assert!(all[0].legacy_ids);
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
            client_token_id: None,
            sign_in_token: None,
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
        assert_eq!(cfg.save_target, SaveTarget::Folder);
    }

    #[test]
    fn single_connection_keeps_primary_and_preserves_other_downloads() {
        let json = r#"{
          "source":{"kind":"romm","url":"https://main","username":"player","access_expires_at":0},
          "romm":{"url":"https://saves","username":"player","access_expires_at":0},
          "sources":[{"id":"other","name":"Other server","kind":"romm","url":"https://other","username":"player","access_expires_at":0}]
        }"#;
        let mut cfg: AppConfig = serde_json::from_str(json).unwrap();
        cfg.single_romm(Path::new("/downloads"));
        assert!(cfg.romm.is_none());
        assert!(matches!(&cfg.source, Some(LibrarySource::Romm(a)) if a.url == "https://main"));
        assert!(matches!(&cfg.sources[0].source, LibrarySource::Downloaded { path } if path == Path::new("/downloads/sources/other")));
        assert_eq!(cfg.save_target, SaveTarget::Folder);
        cfg.single_romm(Path::new("/downloads"));
        assert!(cfg.romm.is_none());
    }

    #[test]
    fn single_connection_promotes_added_server_next_to_local_folder() {
        let json = r#"{
          "source":{"kind":"local","path":"/games"},
          "sources":[{"id":"other","name":"Server","kind":"romm","url":"https://other","username":"player","access_token":"rmm_test","access_expires_at":0}]
        }"#;
        let mut cfg: AppConfig = serde_json::from_str(json).unwrap();
        cfg.single_romm(Path::new("/downloads"));
        assert!(matches!(&cfg.source, Some(LibrarySource::Local { path }) if path == Path::new("/games")));
        assert_eq!(cfg.romm.as_ref().unwrap().access_token, "rmm_test");
        cfg.single_romm(Path::new("/downloads"));
        assert_eq!(cfg.romm.as_ref().unwrap().url, "https://other");
    }

    #[test]
    fn first_source_comes_first_and_can_be_removed() {
        let mut cfg = AppConfig { source: Some(LibrarySource::Local { path: "/games".into() }), ..Default::default() };
        cfg.sources.push(SourceConfig { id: "src-b".into(), name: "B".into(), source: LibrarySource::Local { path: "/more".into() }, legacy_ids: false });
        let ids: Vec<_> = cfg.all_sources().into_iter().map(|s| s.id).collect();
        assert_eq!(ids, ["legacy", "src-b"]);
        assert!(cfg.remove_source("legacy"));
        assert!(cfg.source.is_none());
        assert_eq!(cfg.all_sources().len(), 1);
    }

    #[test]
    fn disconnect_romm_keeps_downloads_and_independent_sources() {
        let json = r#"{
          "source":{"kind":"romm","url":"https://main","username":"player","access_expires_at":0},
          "romm":{"url":"https://saves","username":"player","access_expires_at":0},
          "sources":[{"id":"other","name":"Other server","kind":"romm","url":"https://other","username":"player","access_expires_at":0}]
        }"#;
        let mut cfg: AppConfig = serde_json::from_str(json).unwrap();
        cfg.disconnect_romm("/downloads".into());
        assert!(matches!(&cfg.source, Some(LibrarySource::Downloaded { path }) if path == Path::new("/downloads")));
        assert!(cfg.romm.is_none());
        assert_eq!(cfg.save_target, SaveTarget::Folder);
        assert_eq!(cfg.sources[0].id, "other");

        cfg.source = Some(LibrarySource::Local { path: "/chosen".into() });
        cfg.disconnect_romm("/downloads".into());
        assert!(matches!(&cfg.source, Some(LibrarySource::Local { path }) if path == Path::new("/chosen")));
    }

    #[test]
    fn removing_a_source_only_removes_its_registry_entry() {
        let dir = std::env::temp_dir().join(format!("romora-source-remove-{}", std::process::id()));
        let game = dir.join("roms/snes/game.sfc");
        std::fs::create_dir_all(game.parent().unwrap()).unwrap();
        std::fs::write(&game, b"owned by the player").unwrap();
        let mut cfg = AppConfig::default();
        cfg.sources.push(SourceConfig { id: "folder-a".into(), name: "A".into(), source: LibrarySource::Local { path: dir.clone() }, legacy_ids: false });
        assert!(cfg.remove_source("folder-a"));
        assert!(cfg.sources.is_empty());
        assert_eq!(std::fs::read(&game).unwrap(), b"owned by the player");
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn added_sources_round_trip_without_tokens() {
        let dir = std::env::temp_dir().join(format!("romora-source-config-{}", std::process::id()));
        let cfg = AppConfig {
            sources: vec![SourceConfig {
                id: "src-fixed".into(), name: "Home server".into(), legacy_ids: false,
                source: LibrarySource::Romm(RommAuth { url: "https://romm.example".into(), username: "u".into(), access_token: "a".into(), refresh_token: "r".into(), access_expires_at: 5, client_token_id: None, sign_in_token: None }),
            }],
            ..Default::default()
        };
        cfg.save(&dir).unwrap();
        let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
        assert!(!text.contains("\"r\""), "tokens stay out of config.json: {text}");
        let loaded = AppConfig::load(&dir);
        assert_eq!(loaded.sources[0].id, "src-fixed");
        assert_eq!(loaded.sources[0].name, "Home server");
        assert!(matches!(&loaded.sources[0].source, LibrarySource::Romm(auth) if auth.url == "https://romm.example"));
        std::fs::remove_dir_all(dir).ok();
    }
}
