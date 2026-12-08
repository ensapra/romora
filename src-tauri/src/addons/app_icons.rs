//! App icons: pictures for ports and emulators whose Addons give none, looked up where the
//! app is already published, by its Android app id and repository. Built into Romora and
//! shown as an Addon so it is switched on and off like one (Settings › Addons). Nothing is
//! bundled or kept: these are only addresses, and the Store fetches them when shown, trying
//! each in turn until one loads.

use crate::catalog::Manifest;

pub const ID: &str = "app-icons";

pub const NAME: &str = "App icons";
pub const DESCRIPTION: &str =
    "Icons for emulators whose Addons give none: from IzzyOnDroid and F-Droid by Android app id, else the avatar of the GitHub organisation named after the project.";
pub const HOSTS: [&str; 3] = ["apt.izzysoft.de", "f-droid.org", "github.com"];

/// Where to look for `m`'s icon, best first: the listings of the Android app (IzzyOnDroid,
/// F-Droid), then the avatar of a GitHub owner named after the project (an organisation such
/// as `azahar-emu/azahar`; a developer's own avatar is usually a photo, so not that).
pub fn guesses(m: &Manifest) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(package) = m.build_for("android").and_then(|b| b.android.as_ref()).map(|a| a.package.as_str()).filter(|p| is_package(p)) {
        out.push(format!("https://apt.izzysoft.de/fdroid/repo/{package}/en-US/icon.png"));
        out.push(format!("https://f-droid.org/repo/{package}/en-US/icon.png"));
    }
    let on_github = m.source.forge.is_none() && !m.source.gitlab;
    if let Some((owner, repo)) = m.source.repo.split_once('/').filter(|_| on_github) {
        if named_after_project(owner, repo) {
            out.push(format!("https://github.com/{owner}.png?size=128"));
        }
    }
    out
}

/// An Android app id: dotted letters, digits and underscores, nothing that changes a URL.
fn is_package(p: &str) -> bool {
    p.contains('.') && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
}

/// Whether a repository's owner is the project itself (`ppsspp/ppsspp`, `dolphin-emu/dolphin`,
/// `RPCSX/rpcsx-ui-android`) rather than a developer.
fn named_after_project(owner: &str, repo: &str) -> bool {
    let simple = |s: &str| {
        let s: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        ["emulator", "project", "team", "emu", "org", "dev"]
            .iter()
            .find_map(|end| s.strip_suffix(end).filter(|rest| rest.len() >= 3).map(str::to_string))
            .unwrap_or(s)
    };
    let (o, r) = (simple(owner), simple(repo));
    o.len() >= 3 && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.') && r.starts_with(&o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_named_after_the_project() {
        for (o, r) in [("ppsspp", "ppsspp"), ("azahar-emu", "azahar"), ("dolphin-emu", "dolphin"), ("RPCSX", "rpcsx-ui-android"), ("Vita3K", "Vita3K-builds"), ("ARMSX2", "ARMSX2"), ("melonDS-emu", "melonDS")] {
            assert!(named_after_project(o, r), "{o}/{r}");
        }
        for (o, r) in [("aenu1", "aps3e"), ("skylersaleh", "SkyEmu"), ("rafaelvcaetano", "melonDS-android"), ("libretro", "RetroArch"), ("izzy2lost", "xemu")] {
            assert!(!named_after_project(o, r), "{o}/{r}");
        }
    }

    #[test]
    fn package_ids_only() {
        assert!(is_package("org.azahar_emu.azahar"));
        assert!(!is_package("org.x/../y"));
        assert!(!is_package("plain"));
    }
}
