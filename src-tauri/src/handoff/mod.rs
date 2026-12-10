//! Handoff (https://github.com/ensapra/handoff): a `handoff.json` that a game or emulator
//! ships in its own build, telling any launcher how to start it and which commands move
//! files in (the game, BIOS, keys) and saves in and out. Commands only, never paths, so it
//! works the same on every platform, Android's private app storage included.
//!
//! - `manifest`: the file, its checks and the argument lists it describes
//! - `command`: running a command and reading its answer (desktop process here; Android in `android`)
//! - `files`: finding the player's files and importing them, then `ready`
//! - `saves`: two-way save sync through `saves.export` / `saves.import`
//! - `archive`: checking save archives before they are imported
//!
//! Where Romora finds the file and how play uses it is in `launcher/handoff.rs`.

#[cfg(target_os = "android")]
pub mod android;
pub mod archive;
pub mod command;
pub mod files;
pub mod manifest;
pub mod saves;

pub use command::Runner;
