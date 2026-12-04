//! RomM sign-in tokens live in the system keychain, never in config.json.

use serde::Serialize;

use crate::config::{AppConfig, RommAuth, LibrarySource};
use crate::secrets::{self, SecretStore};


/// Secret store keys: RomM as the game source, and RomM for saves only (games from a folder).
const ROMM_SOURCE_SECRET: &str = "romm";
const ROMM_SAVES_SECRET: &str = "romm-saves";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
pub(super) struct RommTokens {
    access_token: String,
    refresh_token: String,
}

/// Every RomM sign-in in `cfg`, with its secret store key.
fn romm_slots(cfg: &mut AppConfig) -> [(&'static str, Option<&mut RommAuth>); 2] {
    let source = match &mut cfg.source {
        Some(LibrarySource::Romm(a)) => Some(a),
        _ => None,
    };
    [(ROMM_SOURCE_SECRET, source), (ROMM_SAVES_SECRET, cfg.romm.as_mut())]
}

/// The tokens of each RomM sign-in in `cfg`, by secret store key.
pub(super) fn romm_tokens(cfg: &mut AppConfig) -> [(&'static str, Option<RommTokens>); 2] {
    romm_slots(cfg).map(|(key, auth)| {
        let tokens = auth.filter(|a| !a.refresh_token.is_empty()).map(|a| RommTokens {
            access_token: a.access_token.clone(),
            refresh_token: a.refresh_token.clone(),
        });
        (key, tokens)
    })
}

/// Fills in RomM tokens from the secret store. A config.json written by an older version
/// still holds them; those are moved into the store first. Returns true when config.json
/// should be rewritten so the old copy is gone.
pub(super) fn attach_romm_tokens(cfg: &mut AppConfig, store: &dyn SecretStore) -> bool {
    let mut migrated = false;
    for (key, auth) in romm_slots(cfg) {
        let Some(auth) = auth else { continue };
        if !auth.refresh_token.is_empty() {
            let tokens = RommTokens { access_token: auth.access_token.clone(), refresh_token: auth.refresh_token.clone() };
            migrated |= secrets::set_json(store, key, &tokens).is_ok();
        } else if let Some(t) = secrets::get_json::<RommTokens>(store, key) {
            auth.access_token = t.access_token;
            auth.refresh_token = t.refresh_token;
        }
    }
    migrated
}


#[cfg(test)]
mod tests {
    use super::*;

    fn romm_config(access: &str, refresh: &str) -> AppConfig {
        AppConfig {
            source: Some(LibrarySource::Romm(RommAuth {
                url: "https://romm".into(),
                username: "pau".into(),
                access_token: access.into(),
                refresh_token: refresh.into(),
                access_expires_at: 0,
            })),
            ..Default::default()
        }
    }

    #[test]
    fn old_config_tokens_move_to_the_secret_store() {
        let store = crate::secrets::MemoryStore::default();
        let mut cfg = romm_config("a", "r");
        assert!(attach_romm_tokens(&mut cfg, &store), "config.json must be rewritten");
        let saved: RommTokens = secrets::get_json(&store, ROMM_SOURCE_SECRET).unwrap();
        assert_eq!((saved.access_token.as_str(), saved.refresh_token.as_str()), ("a", "r"));

        // Next start: config.json has no tokens; they come back from the store.
        let mut cfg = romm_config("", "");
        assert!(!attach_romm_tokens(&mut cfg, &store));
        assert!(matches!(cfg.source, Some(LibrarySource::Romm(ref a)) if a.refresh_token == "r"));
    }

    #[test]
    fn saves_only_sign_in_has_its_own_secret() {
        let store = crate::secrets::MemoryStore::default();
        let mut cfg = AppConfig {
            source: Some(LibrarySource::Local { path: "/games".into() }),
            romm: match romm_config("a2", "r2").source {
                Some(LibrarySource::Romm(a)) => Some(a),
                _ => None,
            },
            ..Default::default()
        };
        assert!(attach_romm_tokens(&mut cfg, &store));
        assert!(secrets::get_json::<RommTokens>(&store, ROMM_SOURCE_SECRET).is_none());
        let t = romm_tokens(&mut cfg);
        assert_eq!(t[0].1, None);
        assert_eq!(t[1].1.as_ref().map(|t| t.refresh_token.as_str()), Some("r2"));
        cfg.romm = None;
        assert_eq!(romm_tokens(&mut cfg)[1].1, None, "signing out clears the saves secret");
    }

}
