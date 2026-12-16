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
    /// Server id of a client token (see `RommAuth::client_token_id`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    client_token_id: Option<i64>,
}

impl RommTokens {
    fn of(auth: &RommAuth) -> Self {
        Self {
            access_token: auth.access_token.clone(),
            refresh_token: auth.refresh_token.clone(),
            client_token_id: auth.client_token_id,
        }
    }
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
            (key, auth.filter(|a| a.signed_in()).map(|a| RommTokens::of(a)))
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

/// Client tokens Romora created, as (server, token, id), once each.
pub(super) fn client_tokens(cfg: &mut AppConfig) -> Vec<(String, String, i64)> {
    let mut found: Vec<(String, String, i64)> = Vec::new();
    for (_, auth) in romm_slots(cfg) {
        let Some(a) = auth else { continue };
        let Some(id) = a.client_token_id.filter(|_| a.is_client_token()) else { continue };
        if !found.iter().any(|f| f.1 == a.access_token) {
            found.push((a.url.clone(), a.access_token.clone(), id));
        }
    }
    found
}

/// The client tokens of `before` that `after` no longer holds anywhere: replaced by a new
/// sign-in or signed out. They should be revoked so no unused never-expiring token is left.
pub(super) fn dropped_client_tokens(
    before: Vec<(String, String, i64)>,
    after: &[(String, String, i64)],
) -> Vec<(String, String, i64)> {
    before.into_iter().filter(|b| !after.iter().any(|a| a.1 == b.1)).collect()
}

/// What to revoke after a config change, as (server, token to revoke with, id): each dropped
/// client token, with the new sign-in's access token for the same server when there is one,
/// otherwise with itself. Every sign-in token is forgotten here, so none outlives the change.
pub(super) fn revocations(before: Vec<(String, String, i64)>, cfg: &mut AppConfig) -> Vec<(String, String, i64)> {
    let dropped = dropped_client_tokens(before, &client_tokens(cfg));
    let mut signers: Vec<(String, String)> = Vec::new();
    for (_, auth) in romm_slots(cfg) {
        if let Some(a) = auth {
            if let Some(t) = a.sign_in_token.take() {
                signers.push((a.url.clone(), t));
            }
        }
    }
    dropped
        .into_iter()
        .map(|(url, token, id)| {
            let with = signers.iter().find(|s| s.0 == url).map(|s| s.1.clone()).unwrap_or(token);
            (url, with, id)
        })
        .collect()
}

/// Fills in RomM tokens from the secret store. A config.json written by an older version
/// still holds them; those are moved into the store first. Returns true when config.json
/// should be rewritten so the old copy is gone.
pub(super) fn attach_romm_tokens(cfg: &mut AppConfig, store: &dyn SecretStore) -> bool {
    let mut migrated = false;
    for (key, auth) in romm_slots(cfg) {
        let Some(auth) = auth else { continue };
        if !auth.refresh_token.is_empty() {
            migrated |= secrets::set_json(store, &key, &RommTokens::of(auth)).is_ok();
        } else if let Some(t) = secrets::get_json::<RommTokens>(store, &key) {
            auth.access_token = t.access_token;
            auth.refresh_token = t.refresh_token;
            auth.client_token_id = t.client_token_id;
            if auth.is_client_token() {
                auth.access_expires_at = i64::MAX;
            }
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
                client_token_id: None,
                sign_in_token: None,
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

    #[test]
    fn replaced_client_tokens_are_dropped_once() {
        let client = |token: &str, id| RommAuth {
            url: "https://romm".into(),
            username: "pau".into(),
            access_token: token.into(),
            refresh_token: String::new(),
            access_expires_at: i64::MAX,
            client_token_id: Some(id),
            sign_in_token: None,
        };
        let mut cfg = AppConfig { source: Some(LibrarySource::Romm(client("rmm_old", 1))), romm: Some(client("rmm_old", 1)), ..Default::default() };
        let before = client_tokens(&mut cfg);
        assert_eq!(before.len(), 1, "the same token in two places is one token");
        cfg.source = Some(LibrarySource::Romm(client("rmm_new", 2)));
        assert!(dropped_client_tokens(before.clone(), &client_tokens(&mut cfg)).is_empty(), "still used for saves");
        cfg.romm = None;
        let dropped = dropped_client_tokens(before.clone(), &client_tokens(&mut cfg));
        assert_eq!(dropped, vec![("https://romm".to_string(), "rmm_old".to_string(), 1)]);
        // Revoked with the new sign-in's access token, which is then forgotten.
        if let Some(LibrarySource::Romm(a)) = &mut cfg.source {
            a.sign_in_token = Some("jwt".into());
        }
        assert_eq!(revocations(before.clone(), &mut cfg), vec![("https://romm".to_string(), "jwt".to_string(), 1)]);
        assert!(matches!(&cfg.source, Some(LibrarySource::Romm(a)) if a.sign_in_token.is_none()));
        // Without one, the token revokes itself.
        assert_eq!(revocations(before, &mut cfg), vec![("https://romm".to_string(), "rmm_old".to_string(), 1)]);
    }

    #[test]
    fn client_tokens_round_trip_through_the_secret_store() {
        let store = crate::secrets::MemoryStore::default();
        let auth = RommAuth {
            url: "https://romm".into(),
            username: "pau".into(),
            access_token: "rmm_x".into(),
            refresh_token: String::new(),
            access_expires_at: 0,
            client_token_id: Some(7),
            sign_in_token: None,
        };
        let mut cfg = AppConfig { source: Some(LibrarySource::Romm(auth)), ..Default::default() };
        for (key, t) in romm_tokens(&mut cfg) {
            if let Some(t) = t {
                secrets::set_json(&store, &key, &t).unwrap();
            }
        }
        let mut loaded = AppConfig { source: Some(LibrarySource::Romm(RommAuth {
            url: "https://romm".into(),
            username: "pau".into(),
            access_token: String::new(),
            refresh_token: String::new(),
            access_expires_at: 0,
            client_token_id: None,
            sign_in_token: None,
        })), ..Default::default() };
        attach_romm_tokens(&mut loaded, &store);
        let Some(LibrarySource::Romm(a)) = loaded.source else { panic!("source kept") };
        assert!(a.is_client_token() && a.signed_in());
        assert_eq!((a.client_token_id, a.access_expires_at), (Some(7), i64::MAX));
    }
}
