//! Starts and waits for desktop game processes.

use super::spec;

#[cfg(not(target_os = "android"))]
pub(crate) fn run_and_wait(
    cmd: &spec::Command,
    on_spawn: impl FnOnce() -> Result<(), String>,
) -> Result<std::process::ExitStatus, String> {
    let name = cmd
        .program
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    // Unpacked zips and AppImages may have lost their execute bit.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = cmd.program.metadata() {
            let mode = meta.permissions().mode();
            if mode & 0o111 == 0 {
                let _ = std::fs::set_permissions(
                    &cmd.program,
                    std::fs::Permissions::from_mode(mode | 0o755),
                );
            }
        }
    }
    let mut process = std::process::Command::new(&cmd.program);
    process
        .args(&cmd.args)
        .envs(cmd.env.iter().map(|(k, v)| (k, v)))
        .current_dir(&cmd.cwd)
        .stdin(std::process::Stdio::null());
    if cmd.env.iter().any(|(key, _)| key == "APPDIR") {
        process.env_remove("APPIMAGE");
    }
    let mut child = process
        .spawn()
        .map_err(|e| format!("Could not start {name}: {e}"))?;
    if let Err(error) = on_spawn() {
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    child
        .wait()
        .map_err(|e| format!("Lost track of {name}: {e}"))
}
