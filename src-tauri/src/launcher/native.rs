//! Starts and waits for desktop game processes.

use std::path::Path;

use super::{left_running, spec};

/// `install`: for a program that starts the game as a process of its own and closes, its install
/// folder; the session then lasts until every program in it has closed.
#[cfg(not(target_os = "android"))]
pub(crate) fn run_and_wait(
    cmd: &spec::Command,
    install: Option<&Path>,
    on_spawn: impl FnOnce() -> Result<(), String>,
) -> Result<std::process::ExitStatus, String> {
    let name = cmd
        .program
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    spec::ensure_executable(&cmd.program);
    let mut process = std::process::Command::new(&cmd.program);
    process
        .args(&cmd.args)
        .envs(cmd.env.iter().map(|(k, v)| (k, v)))
        .current_dir(&cmd.cwd)
        .stdin(std::process::Stdio::null());
    if cmd.env.iter().any(|(key, _)| key == "APPDIR") {
        process.env_remove("APPIMAGE");
    }
    let left = install.map(left_running::Install::new);
    let mut child = process
        .spawn()
        .map_err(|e| format!("Could not start {name}: {e}"))?;
    if let Err(error) = on_spawn() {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    let status = child
        .wait()
        .map_err(|e| format!("Lost track of {name}: {e}"))?;
    if let Some(left) = left {
        left.wait(std::time::Duration::from_secs(1));
    }
    Ok(status)
}
