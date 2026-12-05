//! Starting the game: a child process on desktop, an intent to another app on Android.

use super::spec;

/// Setup programs may print an actionable `wrong-input <id> <reason>` before failing.
/// Drain both pipes concurrently and retain only their tails, even for verbose compilers.
#[cfg(not(target_os = "android"))]
pub fn run_setup(cmd: &spec::Command) -> Result<(), String> {
    run_setup_with_limits(cmd, std::time::Duration::from_secs(10 * 60), std::time::Duration::from_secs(2))
}

#[cfg(not(target_os = "android"))]
fn run_setup_with_limits(cmd: &spec::Command, inactivity_limit: std::time::Duration, pipe_drain_limit: std::time::Duration) -> Result<(), String> {
    use std::{io::Read, time::{Duration, Instant}};
    #[cfg(unix)] {
        use std::os::unix::fs::PermissionsExt;
        let metadata = cmd.program.metadata().map_err(|e| e.to_string())?;
        std::fs::set_permissions(&cmd.program, std::fs::Permissions::from_mode(metadata.permissions().mode() | 0o100)).map_err(|e| e.to_string())?;
    }
    let mut process = std::process::Command::new(&cmd.program);
    process.args(&cmd.args).envs(cmd.env.iter().map(|(key, value)| (key, value))).current_dir(&cmd.cwd)
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    if cmd.env.iter().any(|(key, _)| key == "APPDIR") { process.env_remove("APPIMAGE"); }
    #[cfg(unix)] { use std::os::unix::process::CommandExt; process.process_group(0); }
    #[cfg(windows)] { use std::os::windows::process::CommandExt; process.creation_flags(0x08000000); }
    let mut child = process.spawn().map_err(|e| format!("Could not start preparation: {e}"))?;
    let process_group = child.id();
    let mut cpu_tracker = CpuTracker::new(&child, process_group);
    let mut last_cpu = cpu_tracker.sample(&child, process_group);
    let stdout = child.stdout.take().ok_or("Missing preparation output")?;
    let stderr = child.stderr.take().ok_or("Missing preparation error output")?;
    let (tx, rx) = std::sync::mpsc::channel::<(bool, Vec<u8>)>();
    fn forward(mut pipe: impl Read + Send + 'static, is_err: bool, tx: std::sync::mpsc::Sender<(bool, Vec<u8>)>) {
        std::thread::spawn(move || {
            let mut bytes = [0u8; 4096];
            loop {
                match pipe.read(&mut bytes) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => if tx.send((is_err, bytes[..n].to_vec())).is_err() { break; },
                }
            }
        });
    }
    forward(stdout, false, tx.clone());
    forward(stderr, true, tx.clone());
    drop(tx);
    let completion = cmd.completion.as_ref();
    let mut changed = completion.map(|c| vec![false; c.markers.len()]).unwrap_or_default();
    let mut out = std::collections::VecDeque::new();
    let mut err = std::collections::VecDeque::new();
    let mut last_activity = Instant::now();
    let mut child_status = None;
    let mut already_built = false;
    let mut failure_deadline = None;
    let mut stopped_builder_deadline = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
                Ok((is_err, bytes)) => {
                    let kept = if is_err { &mut err } else { &mut out };
                    kept.extend(bytes);
                    while kept.len() > 32768 { kept.pop_front(); }
                    if !is_err && String::from_utf8_lossy(&out.iter().copied().collect::<Vec<_>>()).lines().any(|line| line.trim().eq_ignore_ascii_case("progress 1 Already built")) { already_built = true; }
                    last_activity = Instant::now();
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(Duration::from_millis(200)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        if let Some(completion) = completion {
            for (index, (path, before)) in completion.markers.iter().enumerate() {
                if !changed[index] {
                    if let Ok(metadata) = std::fs::metadata(path) {
                        let metadata_changed = before.as_ref().is_none_or(|stamp| stamp.size != metadata.len() || stamp.modified != metadata.modified().ok());
                        if metadata_changed {
                            if let Ok(after) = crate::recomp::MarkerStamp::read(path) {
                                if after.as_ref().is_some_and(|stamp| stamp.changed_from(before.as_ref(), after.as_ref())) {
                                    changed[index] = true;
                                    last_activity = Instant::now();
                                }
                            }
                        }
                    }
                }
            }
            if !changed.is_empty() && changed.iter().all(|done| *done) { return Ok(()); }
        }
        if child_status.is_none() { child_status = child.try_wait().map_err(|e| e.to_string())?; }
        if let Some(status) = child_status {
            if !status.success() {
                let deadline = failure_deadline.get_or_insert_with(|| Instant::now() + pipe_drain_limit);
                let mut disconnected = false;
                loop {
                    match rx.try_recv() {
                        Ok((is_err, bytes)) => {
                            let kept = if is_err { &mut err } else { &mut out };
                            kept.extend(bytes);
                            while kept.len() > 32768 { kept.pop_front(); }
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => { disconnected = true; break; }
                    }
                }
                if Instant::now() >= *deadline || disconnected {
                    let out_text = String::from_utf8_lossy(&out.iter().copied().collect::<Vec<_>>()).into_owned();
                    let err_text = String::from_utf8_lossy(&err.iter().copied().collect::<Vec<_>>()).into_owned();
                    let detail = out_text.lines().chain(err_text.lines()).find(|line| line.starts_with("wrong-input "));
                    return Err(detail.map(str::to_owned).unwrap_or_else(|| format!("Preparation failed ({status})\n{out_text}\n{err_text}")));
                }
            }
            if completion.is_none() && status.success() { return Ok(()); }
            if status.success() && already_built { return Ok(()); }
            if status.success() && !cpu_tracker.has_active(&child, process_group) {
                let deadline = stopped_builder_deadline.get_or_insert_with(|| Instant::now() + pipe_drain_limit);
                if Instant::now() >= *deadline {
                    let out_text = String::from_utf8_lossy(&out.iter().copied().collect::<Vec<_>>()).into_owned();
                    let err_text = String::from_utf8_lossy(&err.iter().copied().collect::<Vec<_>>()).into_owned();
                    return Err(format!("Preparation exited successfully without rewriting its output markers\n{out_text}\n{err_text}"));
                }
            } else if status.success() {
                stopped_builder_deadline = None;
            }
        }
        let cpu = cpu_tracker.sample(&child, process_group);
        if cpu != last_cpu { last_cpu = cpu; last_activity = Instant::now(); }
        if last_activity.elapsed() >= inactivity_limit {
            let _ = child.kill();
            return Err(format!("Preparation made no progress for {} seconds; stop it and try again", inactivity_limit.as_secs()));
        }
    }
}

/// Sum user and system CPU ticks for the setup process group, including builders that
/// outlive the launcher child. The child is started in its own group above.
#[cfg(target_os = "linux")]
struct CpuTracker;
#[cfg(target_os = "linux")]
impl CpuTracker {
    fn new(_child: &std::process::Child, _group: u32) -> Self { Self }
    fn sample(&mut self, _child: &std::process::Child, group: u32) -> Option<u64> { process_group_cpu_ticks(group) }
    fn has_active(&self, _child: &std::process::Child, group: u32) -> bool { process_group_active(group) }
}
#[cfg(target_os = "linux")]
fn process_group_cpu_ticks(group: u32) -> Option<u64> {
    let mut total = 0u64;
    let mut found = false;
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        let pid = entry.file_name().to_string_lossy().parse::<u32>().ok();
        let Some(pid) = pid else { continue };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else { continue };
        let Some((_, tail)) = stat.rsplit_once(") ") else { continue };
        let fields: Vec<&str> = tail.split_whitespace().collect();
        // tail begins at field 3 (state); pgrp is field 5, utime/stime are 14/15.
        if fields.get(2).and_then(|n| n.parse::<u32>().ok()) == Some(group) {
            let Some(ticks) = fields.get(11).and_then(|n| n.parse::<u64>().ok()).zip(fields.get(12).and_then(|n| n.parse::<u64>().ok())) else { continue };
            total = total.saturating_add(ticks.0).saturating_add(ticks.1);
            found = true;
        }
    }
    found.then_some(total)
}
#[cfg(target_os = "linux")]
fn process_group_active(group: u32) -> bool {
    std::fs::read_dir("/proc").ok().into_iter().flatten().flatten().any(|entry| {
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else { return false };
        stat.rsplit_once(") ").and_then(|(_, tail)| tail.split_whitespace().nth(2)).and_then(|n| n.parse::<u32>().ok()) == Some(group)
    })
}

#[cfg(windows)]
struct CpuTracker { job: Option<isize> }
#[cfg(windows)]
impl CpuTracker {
    fn new(child: &std::process::Child, _group: u32) -> Self {
        use std::os::windows::io::AsRawHandle;
        type Handle = *mut core::ffi::c_void;
        #[link(name = "kernel32")]
        unsafe extern "system" { fn CreateJobObjectW(attributes: Handle, name: *const u16) -> Handle; fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32; fn CloseHandle(handle: Handle) -> i32; }
        // SAFETY: CreateJobObjectW returns an owned handle, then assignment uses the live child process handle.
        let job = unsafe { CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()) };
        if job.is_null() { return Self { job: None }; }
        let ok = unsafe { AssignProcessToJobObject(job, child.as_raw_handle().cast()) };
        if ok == 0 { unsafe { CloseHandle(job); } return Self { job: None }; }
        Self { job: Some(job as isize) }
    }
    fn sample(&mut self, _child: &std::process::Child, _group: u32) -> Option<u64> {
        #[repr(C)] struct Accounting { user: i64, kernel: i64, this_user: i64, this_kernel: i64, faults: u32, total: u32, active: u32, terminated: u32 }
        #[link(name = "kernel32")]
        unsafe extern "system" { fn QueryInformationJobObject(job: *mut core::ffi::c_void, class: u32, info: *mut core::ffi::c_void, size: u32, returned: *mut u32) -> i32; }
        let handle = self.job? as *mut core::ffi::c_void;
        let mut info = Accounting { user: 0, kernel: 0, this_user: 0, this_kernel: 0, faults: 0, total: 0, active: 0, terminated: 0 };
        // SAFETY: JobObjectBasicAccountingInformation is class 1; info has the documented layout and size.
        let ok = unsafe { QueryInformationJobObject(handle, 1, (&mut info as *mut Accounting).cast(), std::mem::size_of::<Accounting>() as u32, std::ptr::null_mut()) };
        (ok != 0).then_some(info.user as u64 + info.kernel as u64)
    }
    fn has_active(&self, _child: &std::process::Child, _group: u32) -> bool {
        #[repr(C)] struct Accounting { user: i64, kernel: i64, this_user: i64, this_kernel: i64, faults: u32, total: u32, active: u32, terminated: u32 }
        #[link(name = "kernel32")]
        unsafe extern "system" { fn QueryInformationJobObject(job: *mut core::ffi::c_void, class: u32, info: *mut core::ffi::c_void, size: u32, returned: *mut u32) -> i32; }
        let Some(job) = self.job else { return false };
        let mut info = Accounting { user: 0, kernel: 0, this_user: 0, this_kernel: 0, faults: 0, total: 0, active: 0, terminated: 0 };
        // SAFETY: JobObjectBasicAccountingInformation uses this documented fixed layout.
        unsafe { QueryInformationJobObject(job as *mut core::ffi::c_void, 1, (&mut info as *mut Accounting).cast(), std::mem::size_of::<Accounting>() as u32, std::ptr::null_mut()) != 0 && info.active > 0 }
    }
}
#[cfg(windows)]
impl Drop for CpuTracker {
    fn drop(&mut self) {
        #[link(name = "kernel32")]
        unsafe extern "system" { fn CloseHandle(handle: *mut core::ffi::c_void) -> i32; }
        if let Some(job) = self.job { unsafe { CloseHandle(job as *mut core::ffi::c_void); } }
    }
}
#[cfg(not(any(target_os = "linux", windows)))]
struct CpuTracker;
#[cfg(not(any(target_os = "linux", windows)))]
impl CpuTracker {
    fn new(_child: &std::process::Child, _group: u32) -> Self { Self }
    fn sample(&mut self, _child: &std::process::Child, _group: u32) -> Option<u64> { None }
    /// No CPU reading here (macOS), but a builder left running in the process group still
    /// counts as active, so preparation keeps waiting for its markers.
    fn has_active(&self, _child: &std::process::Child, group: u32) -> bool {
        #[cfg(unix)]
        {
            unsafe extern "C" { fn kill(pid: i32, sig: i32) -> i32; }
            // Signal 0 only checks that some process in the group still exists.
            unsafe { kill(-(group as i32), 0) == 0 }
        }
        #[cfg(not(unix))]
        { let _ = group; false }
    }
}

/// Starts a desktop program and blocks until it exits.
#[cfg(not(target_os = "android"))]
pub fn run_and_wait(cmd: &spec::Command, on_spawn: impl FnOnce() -> Result<(), String>) -> Result<std::process::ExitStatus, String> {
    let name = cmd.program.file_name().unwrap_or_default().to_string_lossy().into_owned();
    // Unpacked zips and AppImages may have lost their execute bit.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = cmd.program.metadata() {
            let mode = meta.permissions().mode();
            if mode & 0o111 == 0 {
                let _ = std::fs::set_permissions(&cmd.program, std::fs::Permissions::from_mode(mode | 0o755));
            }
        }
    }
    let mut process = std::process::Command::new(&cmd.program);
    process
        .args(&cmd.args)
        .envs(cmd.env.iter().map(|(k, v)| (k, v)))
        .current_dir(&cmd.cwd)
        .stdin(std::process::Stdio::null());
    if cmd.env.iter().any(|(key, _)| key == "APPDIR") { process.env_remove("APPIMAGE"); }
    let mut child = process.spawn().map_err(|e| format!("Could not start {name}: {e}"))?;
    if let Err(error) = on_spawn() { let _ = child.kill(); let _ = child.wait(); return Err(error); }
    child.wait().map_err(|e| format!("Lost track of {name}: {e}"))
}

#[cfg(all(test, unix, not(target_os = "android")))]
mod setup_tests {
    use super::*;

    #[test]
    fn waits_for_a_completion_marker_written_by_a_detached_builder() {
        use std::{os::unix::fs::PermissionsExt, time::{SystemTime, UNIX_EPOCH}};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("romora-setup-{}-{nonce}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let marker = root.join("built.bin");
        let script = root.join("setup.sh");
        std::fs::write(&script, "#!/bin/sh\n(sleep 0.2; printf built > \"$MARKER\") >/dev/null 2>&1 &\nexit 0\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let command = spec::Command {
            program: script,
            args: vec![],
            cwd: root.clone(),
            env: vec![("MARKER".into(), marker.to_string_lossy().into_owned())],
            completion: Some(crate::recomp::Completion { markers: vec![(marker.clone(), None)] }),
        };
        let result = run_setup_with_limits(&command, std::time::Duration::from_secs(5), std::time::Duration::from_millis(500));
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(std::fs::read(&marker).unwrap(), b"built");
        std::fs::remove_dir_all(root).unwrap();
    }

    fn fixture(script_text: &str, marker_before: Option<&[u8]>) -> (std::path::PathBuf, spec::Command, std::path::PathBuf) {
        use std::{os::unix::fs::PermissionsExt, time::{SystemTime, UNIX_EPOCH}};
        let nonce = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("romora-runner-{}-{nonce}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let marker = root.join("done.bin");
        if let Some(bytes) = marker_before { std::fs::write(&marker, bytes).unwrap(); }
        let script = root.join("setup.sh");
        std::fs::write(&script, script_text).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let command = spec::Command { program: script, args: vec![], cwd: root.clone(), env: vec![("MARKER".into(), marker.to_string_lossy().into_owned())], completion: None };
        (root, command, marker)
    }

    #[test]
    fn success_without_done_uses_child_exit_status() {
        let (root, command, _) = fixture("#!/bin/sh\necho ok\nexit 0\n", None);
        assert!(run_setup_with_limits(&command, std::time::Duration::from_secs(1), std::time::Duration::from_millis(30)).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn wrong_input_nonzero_exit_fails_promptly_with_reason() {
        for with_done in [false, true] {
            let (root, mut command, marker) = fixture("#!/bin/sh\ni=0; while [ $i -lt 200 ]; do echo filler; i=$((i+1)); done\necho 'wrong-input rom-file Bad checksum' >&2\nexit 1\n", None);
            if with_done { command.completion = Some(crate::recomp::Completion { markers: vec![(marker, None)] }); }
            let error = run_setup_with_limits(&command, std::time::Duration::from_secs(1), std::time::Duration::from_millis(100)).unwrap_err();
            assert!(error.contains("wrong-input rom-file Bad checksum"), "{error}");
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn already_built_shortcuts_with_stale_markers() {
        let (root, mut command, marker) = fixture("#!/bin/sh\necho 'progress 1 Already built'\nexit 0\n", Some(b"old"));
        command.completion = Some(crate::recomp::Completion { markers: vec![(marker, crate::recomp::MarkerStamp::read(&root.join("done.bin")).unwrap())] });
        assert!(run_setup_with_limits(&command, std::time::Duration::from_secs(1), std::time::Duration::from_millis(30)).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ordinary_text_containing_already_built_is_not_a_shortcut() {
        let (root, mut command, marker) = fixture("#!/bin/sh\necho 'The game is not already built'\nexit 0\n", Some(b"old"));
        command.completion = Some(crate::recomp::Completion { markers: vec![(marker.clone(), crate::recomp::MarkerStamp::read(&marker).unwrap())] });
        let error = run_setup_with_limits(&command, std::time::Duration::from_secs(1), std::time::Duration::from_millis(30)).unwrap_err();
        assert!(error.contains("without rewriting"), "{error}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn successful_exit_without_builder_or_fresh_marker_fails_promptly() {
        let (root, mut command, marker) = fixture("#!/bin/sh\necho setup-done\nexit 0\n", Some(b"stale"));
        command.completion = Some(crate::recomp::Completion { markers: vec![(marker.clone(), crate::recomp::MarkerStamp::read(&marker).unwrap())] });
        let error = run_setup_with_limits(&command, std::time::Duration::from_secs(2), std::time::Duration::from_millis(30)).unwrap_err();
        assert!(error.contains("without rewriting"), "{error}");
        assert!(error.contains("setup-done"), "{error}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stale_marker_times_out_and_rewritten_marker_completes() {
        let (root, mut command, marker) = fixture("#!/bin/sh\nsleep 1\nexit 0\n", Some(b"old"));
        command.completion = Some(crate::recomp::Completion { markers: vec![(marker.clone(), crate::recomp::MarkerStamp::read(&marker).unwrap())] });
        let error = run_setup_with_limits(&command, std::time::Duration::from_millis(250), std::time::Duration::from_millis(30)).unwrap_err();
        assert!(error.contains("no progress"), "{error}");
        std::fs::write(&command.program, "#!/bin/sh\nprintf new > \"$MARKER\"\nexit 0\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&command.program, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(run_setup_with_limits(&command, std::time::Duration::from_secs(1), std::time::Duration::from_millis(30)).is_ok());
        assert_eq!(std::fs::read(marker).unwrap(), b"new");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn inherited_pipe_does_not_block_marker_completion() {
        let (root, mut command, marker) = fixture("#!/bin/sh\n(sleep 0.3; echo helper-still-alive; printf done > \"$MARKER\") &\nexit 0\n", None);
        command.completion = Some(crate::recomp::Completion { markers: vec![(marker.clone(), None)] });
        assert!(run_setup_with_limits(&command, std::time::Duration::from_secs(2), std::time::Duration::from_millis(100)).is_ok());
        assert_eq!(std::fs::read(marker).unwrap(), b"done");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn descendant_cpu_activity_resets_inactivity_timer() {
        let (root, mut command, marker) = fixture("#!/bin/sh\n(s=0; while [ $s -lt 500000 ]; do s=$((s+1)); done; printf done > \"$MARKER\") &\nexit 0\n", None);
        command.completion = Some(crate::recomp::Completion { markers: vec![(marker.clone(), None)] });
        let result = run_setup_with_limits(&command, std::time::Duration::from_millis(100), std::time::Duration::from_millis(30));
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(std::fs::read(marker).unwrap(), b"done");
        std::fs::remove_dir_all(root).unwrap();
    }
}

/// Runs `f` with a JNI environment and the application context, turning a Java exception
/// into an error.
#[cfg(target_os = "android")]
fn with_android<T>(
    f: impl FnOnce(&mut jni::JNIEnv, &jni::objects::JObject) -> jni::errors::Result<T>,
) -> Result<T, String> {
    use jni::objects::JObject;
    use jni::JavaVM;

    let ctx = ndk_context::android_context();
    // SAFETY: tao initialises the Android context with the app's JavaVM and application
    // context before any Tauri command can run, and both live as long as the process.
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| e.to_string())?;
    let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
    let context = unsafe { JObject::from_raw(ctx.context().cast()) };
    let outcome = f(&mut env, &context);
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_describe();
        let _ = env.exception_clear();
        return Err("Android refused the request".into());
    }
    outcome.map_err(|e| e.to_string())
}

/// A `content://` link to a file through Romora's FileProvider, which the app the game is
/// handed to may read for as long as it runs. Emulator apps cannot open Romora's own
/// folders directly. See `scripts/android-setup.mjs` for the folders it may share.
#[cfg(target_os = "android")]
pub fn content_uri(path: &std::path::Path) -> Result<String, String> {
    use jni::objects::{JClass, JObject, JString, JValue};

    with_android(|env, context| {
        let package = env.call_method(context, "getPackageName", "()Ljava/lang/String;", &[])?.l()?;
        let package: String = env.get_string(&JString::from(package))?.into();
        let authority = env.new_string(format!("{package}.fileprovider"))?;
        let text = env.new_string(path.to_string_lossy())?;
        let file = env.new_object("java/io/File", "(Ljava/lang/String;)V", &[JValue::from(&text)])?;
        // App classes are not visible to a native thread's default class loader.
        let loader = env.call_method(context, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?.l()?;
        let name = env.new_string("androidx.core.content.FileProvider")?;
        let class = env
            .call_method(&loader, "loadClass", "(Ljava/lang/String;)Ljava/lang/Class;", &[JValue::from(&name)])?
            .l()?;
        let class = JClass::from(class);
        let uri = env
            .call_static_method(
                &class,
                "getUriForFile",
                "(Landroid/content/Context;Ljava/lang/String;Ljava/io/File;)Landroid/net/Uri;",
                &[JValue::from(context), JValue::from(&authority), JValue::from(&file)],
            )?
            .l()?;
        let text: JObject = env.call_method(&uri, "toString", "()Ljava/lang/String;", &[])?.l()?;
        Ok(env.get_string(&JString::from(text))?.into())
    })
    .map_err(|e| format!("Could not share {} with the emulator: {e}", path.display()))
}

/// Hands the game to another Android app. Returns once Android accepted the intent; the
/// session ends when Romora comes back to the front.
#[cfg(target_os = "android")]
pub fn start_intent(intent: &spec::Intent) -> Result<(), String> {
    use jni::objects::JValue;

    with_android(|env, context| {
        let action = env.new_string(&intent.action)?;
        let i = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::from(&action)])?;
        if let Some(data) = &intent.data {
            let text = env.new_string(data)?;
            let uri = env
                .call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::from(&text)])?
                .l()?;
            env.call_method(&i, "setData", "(Landroid/net/Uri;)Landroid/content/Intent;", &[JValue::from(&uri)])?;
        }
        let package = env.new_string(&intent.package)?;
        match &intent.activity {
            Some(activity) => {
                let full = if activity.starts_with('.') { format!("{}{activity}", intent.package) } else { activity.clone() };
                let class = env.new_string(full)?;
                env.call_method(
                    &i,
                    "setClassName",
                    "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                    &[JValue::from(&package), JValue::from(&class)],
                )?;
            }
            None => {
                env.call_method(&i, "setPackage", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::from(&package)])?;
            }
        }
        for (k, v) in &intent.extras {
            let (k, v) = (env.new_string(k)?, env.new_string(v)?);
            env.call_method(
                &i,
                "putExtra",
                "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
                &[JValue::from(&k), JValue::from(&v)],
            )?;
        }
        // NEW_TASK (needed from the application context), CLEAR_TASK (start the game fresh
        // rather than resume the emulator's last screen), and read and write access to the
        // content:// link, so the emulator can open the ROM and keep its saves beside it.
        const FLAGS: i32 = 0x1000_0000 | 0x0000_8000 | 0x0000_0001 | 0x0000_0002;
        env.call_method(&i, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(FLAGS)])?;
        env.call_method(context, "startActivity", "(Landroid/content/Intent;)V", &[JValue::from(&i)])?;
        Ok(())
    })
    .map_err(|_| format!("Android could not open {}. Is it installed?", intent.package))
}
