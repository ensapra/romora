//! Android side of Handoff, through `android/HandoffPlugin.kt`: reading `assets/handoff.json`
//! from an installed app, starting it, and sending it commands with
//! `startActivityForResult`, one file shared as a `content://` link per command.
//! Every call here waits for the answer, so call it off the async runtime.

use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{AppHandle, Manager, Wry};

use super::command::{Access, Call, Outcome, Runner};
use super::manifest::{fill, Values};

struct HandoffPlugin(PluginHandle<Wry>);

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::<Wry>::new("handoff")
        .setup(|app, api| {
            let handle = api.register_android_plugin("dev.romora.app", "HandoffPlugin")?;
            app.manage(HandoffPlugin(handle));
            Ok(())
        })
        .build()
}

fn handle(app: &AppHandle) -> Result<&PluginHandle<Wry>, String> {
    app.try_state::<HandoffPlugin>().map(|s| &s.inner().0).ok_or_else(|| "The Handoff bridge is not available".into())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PackageArgs<'a> {
    package_name: &'a str,
}

#[derive(Deserialize)]
struct ManifestReply {
    #[serde(default)]
    json: Option<String>,
}

/// The app's `assets/handoff.json`, if it ships one.
pub fn manifest(app: &AppHandle, package: &str) -> Result<Option<String>, String> {
    let reply: ManifestReply = handle(app)?.run_mobile_plugin("manifest", PackageArgs { package_name: package }).map_err(|e| e.to_string())?;
    Ok(reply.json)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchArgs<'a> {
    package_name: &'a str,
    args: &'a [String],
    rom: Option<String>,
    close_notice: bool,
}

/// Starts the app: its launcher activity, or with a game file `ACTION_VIEW` on that file.
/// `args` are already filled (`{rom}` as `-`). With `close_notice`, the game gets a
/// `handoff_closed` notice to send when it closes (see `closed`).
pub fn launch(app: &AppHandle, package: &str, args: &[String], rom: Option<&Path>, close_notice: bool) -> Result<(), String> {
    handle(app)?
        .run_mobile_plugin::<serde_json::Value>("launch", LaunchArgs { package_name: package, args, rom: rom.map(|p| p.to_string_lossy().into_owned()), close_notice })
        .map(drop)
        .map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct ClosedReply {
    #[serde(default)]
    closed: bool,
}

/// Whether the game sent its close notice since it was started. Answered once.
pub fn closed(app: &AppHandle, package: &str) -> bool {
    handle(app)
        .and_then(|h| h.run_mobile_plugin::<ClosedReply>("closed", PackageArgs { package_name: package }).map_err(|e| e.to_string()))
        .is_ok_and(|r| r.closed)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CommandArgs<'a> {
    package_name: &'a str,
    args: Vec<String>,
    file: Option<String>,
    write: bool,
    rom: Option<String>,
}

#[derive(Deserialize)]
struct CommandReply {
    code: i32,
    #[serde(default)]
    info: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    missing: Vec<String>,
}

/// Commands for one installed app.
pub struct App {
    pub app: AppHandle,
    pub package: String,
}

impl Runner for App {
    fn run(&self, call: &Call) -> Result<Outcome, String> {
        let args = fill(call.command, &Values { rom: call.rom.map(|_| "-"), file: call.file.map(|_| "-"), game: call.game })?;
        let request = CommandArgs {
            package_name: &self.package,
            args,
            file: call.file.map(|(p, _)| p.to_string_lossy().into_owned()),
            write: matches!(call.file, Some((_, Access::Write))),
            rom: call.rom.filter(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()),
        };
        let reply: CommandReply = handle(&self.app)?.run_mobile_plugin("command", request).map_err(|e| e.to_string())?;
        Ok(Outcome::from_android(reply.code, reply.info, reply.error, reply.missing))
    }
}
