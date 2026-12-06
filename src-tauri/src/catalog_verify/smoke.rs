//! Starts a program for a few seconds, the way a player's first launch would, to catch
//! downloads that can't even start on their system: a missing DLL, a wrong architecture,
//! a library left out of the package. Test machines have no GPU or controller, so a program
//! that starts and then crashes or quits is only a warning; one that can't start fails.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::report::Status;

/// How the program ended within the time it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exit {
    StillRunning,
    Code(i32),
    Signal(i32),
    CouldNotStart(String),
}

/// Windows NTSTATUS codes for a program its system can't load: a DLL or one of its
/// functions is missing, or the file is for another architecture.
const WINDOWS_LOAD_FAILURES: &[(u32, &str)] = &[
    (0xC000_0135, "a DLL it needs is missing"),
    (0xC000_0139, "a DLL it needs lacks a function (wrong version)"),
    (0xC000_007B, "it or one of its DLLs is for another architecture"),
    (0xC000_0142, "a DLL failed to start"),
];

/// Starts `program` in its own folder, gives it `wait`, then stops it and everything it started.
pub fn launch(program: &Path, wait: Duration, scratch: &Path) -> (Status, String) {
    let stderr_path = scratch.join("stderr.txt");
    let home = scratch.join("home");
    let _ = std::fs::create_dir_all(&home);
    let exit = run(program, wait, &stderr_path, &home);
    let stderr = std::fs::read_to_string(&stderr_path).unwrap_or_default();
    classify(&exit, &stderr)
}

fn run(program: &Path, wait: Duration, stderr_path: &Path, home: &Path) -> Exit {
    let Ok(stderr) = std::fs::File::create(stderr_path) else { return Exit::CouldNotStart("no scratch folder".into()) };
    let mut cmd = Command::new(program);
    cmd.current_dir(program.parent().unwrap_or(Path::new(".")))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr)
        // AppImages need FUSE to mount themselves; test machines may not have it.
        .env("APPIMAGE_EXTRACT_AND_RUN", "1");
    // Never hand a downloaded program the workflow's credentials.
    for (key, _) in std::env::vars_os() {
        let k = key.to_string_lossy().to_uppercase();
        if ["TOKEN", "SECRET", "PASSWORD", "KEY"].iter().any(|w| k.contains(w)) {
            cmd.env_remove(&key);
        }
    }
    if !cfg!(windows) {
        // Settings it writes land in a scratch home, not the test machine's.
        cmd.env("HOME", home).env("XDG_CONFIG_HOME", home.join(".config")).env("XDG_DATA_HOME", home.join(".local/share"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return Exit::CouldNotStart(e.to_string()),
    };
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return exit_of(status),
            Ok(None) if start.elapsed() >= wait => {
                stop_tree(child.id());
                let _ = child.kill();
                let _ = child.wait();
                return Exit::StillRunning;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(e) => return Exit::CouldNotStart(e.to_string()),
        }
    }
}

#[cfg(unix)]
fn exit_of(status: std::process::ExitStatus) -> Exit {
    use std::os::unix::process::ExitStatusExt;
    match (status.code(), status.signal()) {
        (Some(code), _) => Exit::Code(code),
        (None, Some(sig)) => Exit::Signal(sig),
        _ => Exit::Code(-1),
    }
}

#[cfg(not(unix))]
fn exit_of(status: std::process::ExitStatus) -> Exit {
    Exit::Code(status.code().unwrap_or(-1))
}

/// Stops the program and whatever it started (an AppImage's runtime, a launcher's game).
fn stop_tree(pid: u32) {
    let quiet = |mut c: Command| {
        let _ = c.stdout(Stdio::null()).stderr(Stdio::null()).status();
    };
    if cfg!(windows) {
        let mut c = Command::new("taskkill");
        c.args(["/T", "/F", "/PID", &pid.to_string()]);
        quiet(c);
    } else {
        // Its process group, which `process_group(0)` made for it.
        let mut c = Command::new("kill");
        c.args(["-KILL", "--", &format!("-{pid}")]);
        quiet(c);
    }
}

/// The last few lines of what the program wrote, for the report.
fn tail(stderr: &str) -> String {
    let lines: Vec<&str> = stderr.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let tail = lines[lines.len().saturating_sub(3)..].join(" / ");
    if tail.chars().count() > 300 { format!("…{}", tail.chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { tail }
}

fn missing_mac_library(stderr: &str) -> bool {
    stderr.contains("dyld") && stderr.contains("Library not loaded")
}

pub fn classify(exit: &Exit, stderr: &str) -> (Status, String) {
    let said = tail(stderr);
    let with_output = |what: String| if said.is_empty() { what } else { format!("{what}: {said}") };
    match exit {
        Exit::StillRunning => (Status::Ok, "started and kept running".into()),
        Exit::Code(0) => (Status::Ok, "started and quit by itself".into()),
        Exit::CouldNotStart(e) => (Status::Fail, format!("could not be started: {e}")),
        Exit::Code(code) => {
            if let Some((_, why)) = WINDOWS_LOAD_FAILURES.iter().find(|(c, _)| *c as i32 == *code) {
                return (Status::Fail, format!("Windows could not start it: {why} (0x{:08X})", *code as u32));
            }
            // macOS: a framework the app should carry is missing.
            if missing_mac_library(stderr) {
                return (Status::Fail, with_output("macOS could not load a library the app should include".into()));
            }
            if stderr.contains("cannot execute binary file") || stderr.contains("Exec format error") {
                return (Status::Fail, with_output("not a program this system can run".into()));
            }
            // Linux: a system library the test machine lacks. Desktops usually have more, so
            // only a warning, but the list is worth reading.
            if let Some(version) = stderr.split("version `GLIBC_").nth(1).and_then(|r| r.split('\'').next()) {
                return (Status::Warn, format!("needs a newer Linux than the test machine's (glibc {version}); older distributions can't run it"));
            }
            if stderr.contains("error while loading shared libraries") {
                return (Status::Warn, with_output("needs a system library the test machine lacks".into()));
            }
            (Status::Warn, with_output(format!("quit with code {code} (the test machine has no GPU, ROM or controller)")))
        }
        // dyld aborts the program when a library the app should carry is missing.
        Exit::Signal(_) if missing_mac_library(stderr) => {
            (Status::Fail, with_output("macOS could not load a library the app should include".into()))
        }
        Exit::Signal(sig) => (Status::Warn, with_output(format!("crashed (signal {sig}); the test machine has no GPU, ROM or controller"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_programs_that_cannot_start_fail() {
        assert_eq!(classify(&Exit::StillRunning, "").0, Status::Ok);
        assert_eq!(classify(&Exit::Code(0), "").0, Status::Ok);
        assert_eq!(classify(&Exit::CouldNotStart("Exec format error".into()), "").0, Status::Fail);
        let (status, detail) = classify(&Exit::Code(0xC000_0135u32 as i32), "");
        assert_eq!(status, Status::Fail);
        assert!(detail.contains("DLL"), "{detail}");
        assert_eq!(classify(&Exit::Code(1), "dyld[1]: Library not loaded: @rpath/QtCore.framework").0, Status::Fail);
        let (status, detail) = classify(&Exit::Code(127), "app: error while loading shared libraries: libfuse.so.2: cannot open");
        assert_eq!(status, Status::Warn);
        assert!(detail.contains("libfuse.so.2"), "{detail}");
        assert_eq!(classify(&Exit::Signal(11), "Vulkan: no device").0, Status::Warn);
        assert_eq!(classify(&Exit::Signal(6), "dyld[9]: Library not loaded: @rpath/libSDL3.0.dylib").0, Status::Fail);
        let (status, detail) = classify(&Exit::Code(1), "./app: /lib/libc.so.6: version `GLIBC_2.38' not found (required by ./app)");
        assert_eq!(status, Status::Warn);
        assert!(detail.contains("glibc 2.38"), "{detail}");
        assert_eq!(classify(&Exit::Code(3), "").0, Status::Warn);
    }

    #[cfg(unix)]
    #[test]
    fn runs_and_stops_a_program() {
        let dir = std::env::temp_dir().join(format!("romora-smoke-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("app.sh");
        std::fs::write(&script, "#!/bin/sh\necho hello >&2\nsleep 30\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let (status, _) = launch(&script, Duration::from_millis(600), &dir);
        assert_eq!(status, Status::Ok);
        std::fs::write(&script, "#!/bin/sh\necho broken >&2\nexit 4\n").unwrap();
        let (status, detail) = launch(&script, Duration::from_secs(5), &dir);
        assert_eq!(status, Status::Warn);
        assert!(detail.contains("code 4") && detail.contains("broken"), "{detail}");
        std::fs::remove_dir_all(dir).ok();
    }
}
