//! The player's RetroAchievements sign-in, handed to emulators that support it through the
//! `[setup.achievements]` part of their catalog entry, so games unlock achievements without
//! the player signing in inside every emulator.
//!
//! Emulators keep a login token, never the password. Most store it as it is; DuckStation
//! seals it with a key made from the user name (and, outside portable mode, the machine id),
//! so `{ra.token_duckstation}` does the same.

use std::path::Path;

use aes::cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};
use base64::Engine;
use sha2::{Digest, Sha256};

use super::config::{self, Entry};
use super::values::Values;
use crate::catalog::AchievementsSetup;

/// What emulators need to sign in by themselves.
#[derive(Debug, Clone)]
pub struct Login {
    pub user: String,
    pub token: String,
    /// Unix seconds of the sign-in.
    pub login_time: i64,
}

/// Sets the `{ra.*}` placeholders. `portable` is whether the emulator runs in portable
/// mode (its config next to the program), which changes how DuckStation seals the token.
pub fn add_values(values: &mut Values, login: &Login, portable: bool) {
    values
        .set_text("ra.user", &login.user)
        .set_text("ra.token", &login.token)
        .set_text("ra.login_time", &login.login_time.to_string());
    if let Some(key) = duckstation_machine_key(portable) {
        values.set_text("ra.token_duckstation", &duckstation_seal(&login.token, &login.user, &key));
    }
}

/// The values to write and the token file to fill, or None when a value cannot be made on
/// this device (then the emulator is left signed out rather than given a broken token).
pub fn entries(setup: &AchievementsSetup, values: &Values) -> Option<(Vec<Entry>, Option<std::path::PathBuf>)> {
    let entries = config::entries(&setup.values, values).ok()?;
    let file = match &setup.token_file {
        Some(t) => Some(values.fill(t).ok()?.into()),
        None => None,
    };
    Some((entries, file))
}

/// Writes the token to its own file, only when it changed.
pub fn write_token_file(path: &Path, token: &str) -> Result<(), String> {
    if std::fs::read(path).is_ok_and(|b| b == token.as_bytes()) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    }
    std::fs::write(path, token).map_err(|e| format!("Could not write {}: {e}", path.display()))
}

/// DuckStation's machine part of the key: nothing in portable mode, `/etc/machine-id` on
/// Linux. None where Romora cannot read what DuckStation would (Windows outside portable
/// mode, which Romora never uses).
fn duckstation_machine_key(portable: bool) -> Option<Vec<u8>> {
    if portable {
        return Some(Vec::new());
    }
    if cfg!(target_os = "linux") {
        return std::fs::read("/etc/machine-id").ok().filter(|k| !k.is_empty());
    }
    None
}

/// DuckStation's `EncryptLoginToken`: SHA-256 of machine key + user name, hashed 100 more
/// times; AES-128-CBC with the first half as key and the second as IV, zero padded, base64.
fn duckstation_seal(token: &str, user: &str, machine_key: &[u8]) -> String {
    let mut key: [u8; 32] = Sha256::new().chain_update(machine_key).chain_update(user.as_bytes()).finalize().into();
    for _ in 0..100 {
        key = Sha256::digest(key).into();
    }
    let cipher = aes::Aes128::new(GenericArray::from_slice(&key[..16]));
    let mut data = token.as_bytes().to_vec();
    data.resize(data.len().div_ceil(16) * 16, 0);
    let mut prev: [u8; 16] = key[16..].try_into().expect("16 bytes");
    for chunk in data.chunks_mut(16) {
        for (b, p) in chunk.iter_mut().zip(prev) {
            *b ^= p;
        }
        let block = GenericArray::from_mut_slice(chunk);
        cipher.encrypt_block(block);
        prev.copy_from_slice(chunk);
    }
    base64::engine::general_purpose::STANDARD.encode(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seals_tokens_like_duckstation() {
        // Checked with: key = sha256 chain as above, then
        // `openssl enc -aes-128-cbc -nopad -K <key[..16]> -iv <key[16..]>` and base64.
        assert_eq!(duckstation_seal("abcdefghijklmnop", "player", b""), "SGscJDz7RypZ9aN5ohmzog==");
        // Not a multiple of the block size: zero padded to 32 bytes.
        assert_eq!(duckstation_seal("abcdefghijklmnopq", "player", b"machine\n").len(), 44);
        assert_ne!(duckstation_seal("abcdefghijklmnop", "player", b"m"), duckstation_seal("abcdefghijklmnop", "player", b""));
    }

    #[test]
    fn fills_values_and_skips_what_cannot_be_made() {
        let login = Login { user: "player".into(), token: "abcdefghijklmnop".into(), login_time: 1700000000 };
        let mut v = Values::default();
        v.set("config_dir", Path::new("/c"));
        add_values(&mut v, &login, true);
        let setup: AchievementsSetup = toml::from_str(
            "token_file = \"{config_dir}/token.dat\"\n[values.Cheevos]\nEnabled = true\nUsername = \"{ra.user}\"\nToken = \"{ra.token_duckstation}\"\nLoginTimestamp = \"{ra.login_time}\"",
        )
        .unwrap();
        let (entries, file) = entries(&setup, &v).unwrap();
        assert_eq!(file.unwrap(), Path::new("/c/token.dat"));
        let get = |k: &str| entries.iter().find(|e| e.path.last().unwrap() == k).unwrap().value.clone();
        assert_eq!(get("Username").as_str(), Some("player"));
        assert_eq!(get("Token").as_str(), Some("SGscJDz7RypZ9aN5ohmzog=="));
        assert_eq!(get("LoginTimestamp").as_str(), Some("1700000000"));

        // Without the sealed token (no machine key), nothing is written.
        let mut bare = Values::default();
        bare.set("config_dir", Path::new("/c")).set_text("ra.user", "player");
        assert!(super::entries(&setup, &bare).is_none());
    }
}
