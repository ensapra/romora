//! The player's RetroAchievements sign-in, handed to emulators that support it through the
//! `[setup.achievements]` part of their catalog entry, so games unlock achievements without
//! the player signing in inside every emulator.
//!
//! Emulators keep a login token, never the password. Most store it as it is (`{ra.token}`); one
//! that seals it gets `{ra.token_<seal>}`, sealed the same way (see `seal`).

use std::path::Path;

use crate::catalog::AchievementsSetup;

use super::config::{self, Entry};
use super::seal;
use super::values::Values;

/// What emulators need to sign in by themselves.
#[derive(Debug, Clone)]
pub struct Login {
    pub user: String,
    pub token: String,
    /// Unix seconds of the sign-in.
    pub login_time: i64,
}

/// Sets the `{ra.*}` placeholders. `portable` is whether the emulator runs in portable
/// mode (its config next to the program), which can change how it seals the token.
pub fn add_values(values: &mut Values, login: &Login, portable: bool) {
    values
        .set_text("ra.user", &login.user)
        .set_text("ra.token", &login.token)
        .set_text("ra.login_time", &login.login_time.to_string());
    for (name, seal) in seal::SEALS {
        if let Some(sealed) = seal(&login.token, &login.user, portable) {
            values.set_text(&format!("ra.token_{name}"), &sealed);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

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
