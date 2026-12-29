//! Emulator auto-setup: before a game starts, Romora makes sure the emulator has the BIOS
//! files it needs and writes the settings from its catalog entry into the emulator's own
//! config file, so the game opens fullscreen, finds its BIOS, saves where sync can see them
//! and takes a controller without the player opening the emulator's menus.
//!
//! Everything an emulator needs is data in its Addon entry (`setup` and `bios`, usually from
//! Addons such as Romora's own), so supporting another emulator is a data change, not a code change.
//!
//! - `values`: the `{placeholders}` and what they stand for
//! - `ini`, `config`: editing config files in place
//! - `bios`: checking for BIOS files; `firmware`: getting them from RomM
//! - `achievements`: the player's RetroAchievements sign-in, for emulators that support it;
//!   `seal`: how some of them seal its token
//! - `folders`: the program's own folders; `adopt`: bringing in what older ones hold
//! - `configure`: all of it together, before a game starts (desktop)
//! - `missing`: what to tell the player when a BIOS isn't there; `validate`: checking entries

#[cfg(not(target_os = "android"))]
pub mod achievements;
#[cfg(not(target_os = "android"))]
mod adopt;
mod bios;
#[cfg(not(target_os = "android"))]
mod config;
#[cfg(not(target_os = "android"))]
mod configure;
pub mod firmware;
mod folders;
pub(crate) mod ini;
mod missing;
#[cfg(not(target_os = "android"))]
mod seal;
mod validate;
mod values;
#[cfg(test)]
mod tests;

#[cfg(not(target_os = "android"))]
pub use configure::{Env, Launch, configure, fill_args};
pub use folders::own_folders;
pub use missing::{MissingBios, check_bios, uses_bios};
pub use validate::validate;
#[cfg(not(target_os = "android"))]
pub use values::Values;

