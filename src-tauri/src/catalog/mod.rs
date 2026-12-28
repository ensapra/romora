//! The entries Romora installs and plays: ports and emulators, as Addons list them (see
//! `addons/` and `docs/addons.md`). An Addon's script returns entries in this shape; the
//! Addon host checks each one, gives it its project id and merges entries for the same
//! project from different Addons into one.

mod build;
mod manifest;
mod saves;
mod setup;
mod source;
#[cfg(test)]
pub mod tests;

pub use build::{AndroidLaunch, Build, Method};
#[cfg(test)]
pub use manifest::Launch;
pub use manifest::{GameRef, Kind, Manifest, Rating, Support, Tier};
#[cfg(test)]
pub use saves::SameSaves;
pub use saves::{SaveFind, SaveFormat, SaveLocation, SaveMatching, SaveShape};
#[cfg(not(target_os = "android"))]
pub use setup::{AchievementsSetup, Adopt};
pub use setup::{Bios, ConfigFormat, KnownFile, Setup, SyncFile};
pub use source::{Page, Source, SourceRef, key_of};
use source::id_for;

use std::collections::BTreeMap;

/// Every entry the enabled Addons list, merged by project.
pub fn all() -> std::sync::Arc<Vec<Manifest>> {
    crate::addons::entries()
}

/// The entry with project id `id`, also under an id it had before its repository was renamed.
pub fn find(id: &str) -> Option<Manifest> {
    let all = all();
    all.iter()
        .find(|m| m.id == id)
        .or_else(|| {
            all.iter().find(|m| {
                m.source.renamed_from.iter().any(|old| id_for(&Source { repo: old.clone(), ..m.source.clone() }) == id)
            })
        })
        .cloned()
}

/// Platform id of the running build, as used in builds.
pub fn current_platform() -> &'static str {
    crate::platform::current().catalog_id
}

/// The ids a device's platform answers to, most specific first: a Mac takes
/// `macos-aarch64` (or `macos-x86_64`) builds, then `macos` ones, which are universal.
pub fn platform_ids(platform: &str) -> impl Iterator<Item = &str> {
    let family = platform.strip_prefix("macos-").map(|_| "macos");
    std::iter::once(platform).chain(family)
}

/// The value for a platform id in a per-platform table, following `platform_ids`.
fn lookup<'a, V>(table: &'a BTreeMap<String, V>, platform: &str) -> Option<&'a V> {
    platform_ids(platform).find_map(|p| table.get(p))
}

/// Whether `id` is a platform id entries may use.
pub fn known_platform(id: &str) -> bool {
    const KNOWN: &[&str] = &[
        "windows-x86_64", "linux-x86_64", "linux-aarch64", "android", "macos", "macos-aarch64", "macos-x86_64",
    ];
    KNOWN.contains(&id)
}
