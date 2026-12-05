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

/// Every RomM sign-in in `cfg`, with its secret store key: the first source, the saves-only
/// sign-in, then one per added RomM source (`romm-source-<id>`).
fn romm_slots(cfg: &mut AppConfig) -> Vec<(String, Option<&mut RommAuth>)> {
    let source = match &mut cfg.source {
        Some(LibrarySource::Romm(a)) => Some(a),
        _ => None,
    };
    let mut slots = vec![(ROMM_SOURCE_SECRET.to_string(), source), (ROMM_SAVES_SECRET.to_string(), cfg.romm.as_mut())];
    for extra in cfg.sources.iter_mut() {
        if let LibrarySource::Romm(a) = &mut extra.source {
            slots.push((format!("romm-source-{}", extra.id), Some(a)));
        }
    }
    slots
}

/// The tokens of each RomM sign-in in `cfg`, by secret store key.
pub(super) fn romm_tokens(cfg: &mut AppConfig) -> Vec<(String, Option<RommTokens>)> {
    romm_slots(cfg)
        .into_iter()
        .map(|(key, auth)| {
            let tokens = auth.filter(|a| !a.refresh_token.is_empty()).map(|a| RommTokens {
                access_token: a.access_token.clone(),
                refresh_token: a.refresh_token.clone(),
            });
            (key, tokens)
        })
        .collect()
}

/// Keys whose tokens changed between two `romm_tokens` results, with the new value
/// (`None`: delete it). A removed source's key shows up with `None`.
pub(super) fn changed_tokens(
    before: Vec<(String, Option<RommTokens>)>,
    after: Vec<(String, Option<RommTokens>)>,
) -> Vec<(String, Option<RommTokens>)> {
    let old: std::collections::HashMap<_, _> = before.into_iter().collect();
    let mut changed = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (key, new) in after {
        seen.insert(key.clone());
        if old.get(&key).cloned().flatten() != new {
            changed.push((key, new));
        }
    }
    for (key, value) in old {
        if !seen.contains(&key) && value.is_some() {
            changed.push((key, None));
        }
    }
    changed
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
            migrated |= secrets::set_json(store, &key, &tokens).is_ok();
        } else if let Some(t) = secrets::get_json::<RommTokens>(store, &key) {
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

    #[test]
    fn added_romm_sources_get_their_own_secret_and_removal_deletes_it() {
        let mut cfg = AppConfig::default();
        let before = romm_tokens(&mut cfg);
        let auth = match romm_config("a3", "r3").source { Some(LibrarySource::Romm(a)) => a, _ => unreachable!() };
        cfg.sources.push(crate::config::SourceConfig { id: "src-x".into(), name: "X".into(), source: LibrarySource::Romm(auth), legacy_ids: false });
        let added = romm_tokens(&mut cfg);
        let changes = changed_tokens(before, added.clone());
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].0, "romm-source-src-x");
        cfg.sources.clear();
        let removed = changed_tokens(added, romm_tokens(&mut cfg));
        assert_eq!(removed, vec![("romm-source-src-x".to_string(), None)]);
    }

}
