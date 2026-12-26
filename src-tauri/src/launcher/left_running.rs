//! Programs of an install that keep running after the one Romora started has closed: launchers
//! that start the game as a process of its own.

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

/// The programs that run from one install folder.
pub(super) struct Install {
    /// The folder, as the system may spell it.
    folders: Vec<String>,
    /// What already ran from it before this session: not waited for.
    before: HashSet<u32>,
}

impl Install {
    pub(super) fn new(folder: &Path) -> Self {
        let real = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
        let mut folders = vec![comparable(folder), comparable(&real)];
        folders.dedup();
        let mut install = Self { folders, before: HashSet::new() };
        install.before = install.running().into_iter().collect();
        install
    }

    /// Returns once nothing started since runs from the folder. Looks twice, `pause` apart: a
    /// helper from elsewhere (the system's Python) may be about to start the game.
    pub(super) fn wait(&self, pause: Duration) {
        let mut quiet = 0;
        while quiet < 2 {
            let busy = self.running().iter().any(|pid| !self.before.contains(pid));
            quiet = if busy { 0 } else { quiet + 1 };
            if quiet < 2 {
                std::thread::sleep(pause);
            }
        }
    }

    fn running(&self) -> Vec<u32> {
        programs().into_iter().filter(|(_, path)| self.holds(path)).map(|(pid, _)| pid).collect()
    }

    fn holds(&self, program: &str) -> bool {
        self.folders.iter().any(|dir| program.strip_prefix(dir.as_str()).is_some_and(|rest| rest.starts_with(['/', '\\'])))
    }
}

/// A path as this system compares them: Windows ignores case and may prefix `\\?\`.
fn comparable(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.strip_prefix(r"\\?\").unwrap_or(&text).replace('/', "\\").trim_end_matches('\\').to_lowercase()
    } else {
        text.trim_end_matches('/').to_string()
    }
}

/// Every process whose program file Romora may see, with that file.
#[cfg(target_os = "linux")]
fn programs() -> Vec<(u32, String)> {
    let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|e| {
            let pid = e.file_name().to_string_lossy().parse().ok()?;
            Some((pid, comparable(&std::fs::read_link(e.path().join("exe")).ok()?)))
        })
        .collect()
}

#[cfg(windows)]
fn programs() -> Vec<(u32, String)> {
    use std::os::windows::ffi::OsStringExt;
    type Handle = *mut core::ffi::c_void;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn K32EnumProcesses(ids: *mut u32, bytes: u32, needed: *mut u32) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn QueryFullProcessImageNameW(process: Handle, flags: u32, name: *mut u16, length: *mut u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }
    let mut ids = vec![0u32; 1024];
    let count = loop {
        let bytes = (ids.len() * 4) as u32;
        let mut needed = 0u32;
        // SAFETY: `ids` has room for `bytes` bytes, and `needed` outlives the call.
        if unsafe { K32EnumProcesses(ids.as_mut_ptr(), bytes, &mut needed) } == 0 {
            return Vec::new();
        }
        // A full list may have been cut short.
        if needed < bytes {
            break needed as usize / 4;
        }
        ids.resize(ids.len() * 2, 0);
    };
    let program = |pid: u32| -> Option<(u32, String)> {
        // SAFETY: a plain call; the handle is checked and closed below.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if process.is_null() {
            return None;
        }
        let mut name = vec![0u16; 32_768];
        let mut length = name.len() as u32;
        // SAFETY: `process` is open, and `name` has room for `length` characters.
        let ok = unsafe { QueryFullProcessImageNameW(process, 0, name.as_mut_ptr(), &mut length) };
        // SAFETY: `process` was opened above and is not used again.
        unsafe { CloseHandle(process) };
        let path = std::ffi::OsString::from_wide(&name[..length as usize]);
        (ok != 0).then(|| (pid, comparable(Path::new(&path))))
    };
    ids[..count].iter().filter_map(|&pid| program(pid)).collect()
}

/// macOS launchers become the game themselves, so none is waited for.
#[cfg(not(any(target_os = "linux", windows)))]
fn programs() -> Vec<(u32, String)> {
    Vec::new()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn waits_for_a_game_its_launcher_left_running() {
        let root = std::env::temp_dir().join(format!("romora-left-running-{}", std::process::id()));
        let bin = root.join("game/data/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy("/bin/sleep", bin.join("game")).unwrap();
        let launcher = root.join("game/launcher");
        std::fs::write(&launcher, "#!/bin/sh\nsetsid \"$(dirname \"$0\")/data/bin/game\" \"$1\" >/dev/null 2>&1 &\n").unwrap();
        std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o755)).unwrap();
        let start = |seconds: &str| assert!(std::process::Command::new(&launcher).arg(seconds).status().unwrap().success());

        // A busy computer takes its time to start a program.
        let appear = |install: &Install, count: usize| {
            for _ in 0..200 {
                if install.running().len() == count {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            panic!("{count} programs never ran");
        };

        // One from before the session isn't this session's.
        start("60");
        appear(&Install::new(&root.join("game")), 1);
        let install = Install::new(&root.join("game"));
        assert_eq!(install.before.len(), 1);
        // Neither is a program of another install whose folder starts the same.
        assert!(!install.holds(&comparable(&root.join("game 2/data/bin/game"))));

        start("2");
        appear(&install, 2);
        install.wait(Duration::from_millis(200));
        assert_eq!(install.running(), install.before.iter().copied().collect::<Vec<_>>());
        for pid in &install.before {
            std::process::Command::new("kill").arg(pid.to_string()).status().unwrap();
        }
        std::fs::remove_dir_all(root).ok();
    }
}
