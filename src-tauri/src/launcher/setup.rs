//! Monitors native setup programs and their detached builders.

use super::spec;

/// Setup programs may print an actionable `wrong-input <id> <reason>` before failing.
/// Drain both pipes concurrently and retain only their tails, even for verbose compilers.
#[cfg(not(target_os = "android"))]
pub fn run_setup(cmd: &spec::Command) -> Result<(), String> {
    run_setup_with_limits(
        cmd,
        std::time::Duration::from_secs(10 * 60),
        std::time::Duration::from_secs(2),
    )
}

#[cfg(not(target_os = "android"))]
pub(super) fn run_setup_with_limits(
    cmd: &spec::Command,
    inactivity_limit: std::time::Duration,
    pipe_drain_limit: std::time::Duration,
) -> Result<(), String> {
    use std::{
        io::Read,
        time::{Duration, Instant},
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let metadata = cmd.program.metadata().map_err(|e| e.to_string())?;
        std::fs::set_permissions(
            &cmd.program,
            std::fs::Permissions::from_mode(metadata.permissions().mode() | 0o100),
        )
        .map_err(|e| e.to_string())?;
    }
    let mut process = std::process::Command::new(&cmd.program);
    process
        .args(&cmd.args)
        .envs(cmd.env.iter().map(|(key, value)| (key, value)))
        .current_dir(&cmd.cwd)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    if cmd.env.iter().any(|(key, _)| key == "APPDIR") {
        process.env_remove("APPIMAGE");
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        process.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        process.creation_flags(0x08000000);
    }
    let mut child = spawn_retrying_busy(&mut process)
        .map_err(|e| format!("Could not start preparation: {e}"))?;
    let process_group = child.id();
    let mut cpu_tracker = super::cpu::CpuTracker::new(&child, process_group);
    let mut last_cpu = cpu_tracker.sample(&child, process_group);
    let stdout = child.stdout.take().ok_or("Missing preparation output")?;
    let stderr = child
        .stderr
        .take()
        .ok_or("Missing preparation error output")?;
    let (tx, rx) = std::sync::mpsc::channel::<(bool, Vec<u8>)>();
    fn forward(
        mut pipe: impl Read + Send + 'static,
        is_err: bool,
        tx: std::sync::mpsc::Sender<(bool, Vec<u8>)>,
    ) {
        std::thread::spawn(move || {
            let mut bytes = [0u8; 4096];
            loop {
                match pipe.read(&mut bytes) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx.send((is_err, bytes[..n].to_vec())).is_err() {
                            break;
                        }
                    }
                }
            }
        });
    }
    forward(stdout, false, tx.clone());
    forward(stderr, true, tx.clone());
    drop(tx);
    let completion = cmd.completion.as_ref();
    let mut changed = completion
        .map(|c| vec![false; c.markers.len()])
        .unwrap_or_default();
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
                while kept.len() > 32768 {
                    kept.pop_front();
                }
                if !is_err
                    && String::from_utf8_lossy(&out.iter().copied().collect::<Vec<_>>())
                        .lines()
                        .any(|line| line.trim().eq_ignore_ascii_case("progress 1 Already built"))
                {
                    already_built = true;
                }
                last_activity = Instant::now();
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                std::thread::sleep(Duration::from_millis(200))
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
        }
        if let Some(completion) = completion {
            for (index, (path, before)) in completion.markers.iter().enumerate() {
                if !changed[index] {
                    if let Ok(metadata) = std::fs::metadata(path) {
                        let metadata_changed = before.as_ref().is_none_or(|stamp| {
                            stamp.size != metadata.len()
                                || stamp.modified != metadata.modified().ok()
                        });
                        if metadata_changed {
                            if let Ok(after) = crate::recomp::MarkerStamp::read(path) {
                                if after.as_ref().is_some_and(|stamp| {
                                    stamp.changed_from(before.as_ref(), after.as_ref())
                                }) {
                                    changed[index] = true;
                                    last_activity = Instant::now();
                                }
                            }
                        }
                    }
                }
            }
            if !changed.is_empty() && changed.iter().all(|done| *done) {
                return Ok(());
            }
        }
        if child_status.is_none() {
            child_status = child.try_wait().map_err(|e| e.to_string())?;
        }
        if let Some(status) = child_status {
            if !status.success() {
                let deadline =
                    failure_deadline.get_or_insert_with(|| Instant::now() + pipe_drain_limit);
                let mut disconnected = false;
                loop {
                    match rx.try_recv() {
                        Ok((is_err, bytes)) => {
                            let kept = if is_err { &mut err } else { &mut out };
                            kept.extend(bytes);
                            while kept.len() > 32768 {
                                kept.pop_front();
                            }
                        }
                        Err(std::sync::mpsc::TryRecvError::Empty) => break,
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                            disconnected = true;
                            break;
                        }
                    }
                }
                if Instant::now() >= *deadline || disconnected {
                    let out_text =
                        String::from_utf8_lossy(&out.iter().copied().collect::<Vec<_>>())
                            .into_owned();
                    let err_text =
                        String::from_utf8_lossy(&err.iter().copied().collect::<Vec<_>>())
                            .into_owned();
                    let detail = out_text
                        .lines()
                        .chain(err_text.lines())
                        .find(|line| line.starts_with("wrong-input "));
                    cpu_tracker.terminate(&mut child, process_group);
                    return Err(detail.map(str::to_owned).unwrap_or_else(|| {
                        format!("Preparation failed ({status})\n{out_text}\n{err_text}")
                    }));
                }
            }
            if completion.is_none() && status.success() {
                return Ok(());
            }
            if status.success() && already_built {
                return Ok(());
            }
            if status.success() && !cpu_tracker.has_active(&child, process_group) {
                let deadline = stopped_builder_deadline
                    .get_or_insert_with(|| Instant::now() + pipe_drain_limit);
                if Instant::now() >= *deadline {
                    let out_text =
                        String::from_utf8_lossy(&out.iter().copied().collect::<Vec<_>>())
                            .into_owned();
                    let err_text =
                        String::from_utf8_lossy(&err.iter().copied().collect::<Vec<_>>())
                            .into_owned();
                    cpu_tracker.terminate(&mut child, process_group);
                    return Err(format!(
                        "Preparation exited successfully without rewriting its output markers\n{out_text}\n{err_text}"
                    ));
                }
            } else if status.success() {
                stopped_builder_deadline = None;
            }
        }
        let cpu = cpu_tracker.sample(&child, process_group);
        if cpu != last_cpu {
            last_cpu = cpu;
            last_activity = Instant::now();
        }
        if last_activity.elapsed() >= inactivity_limit {
            cpu_tracker.terminate(&mut child, process_group);
            return Err(format!(
                "Preparation made no progress for {} seconds; stop it and try again",
                inactivity_limit.as_secs()
            ));
        }
    }
}

/// A program written moments ago (just unpacked, or a test script) can briefly fail with
/// "Text file busy" (ETXTBSY) while another thread's forked child still holds the write handle
/// until it execs. That clears within milliseconds, so try again a few times.
fn spawn_retrying_busy(process: &mut std::process::Command) -> std::io::Result<std::process::Child> {
    const ETXTBSY: i32 = 26;
    let mut attempt = 0;
    loop {
        match process.spawn() {
            Err(e) if cfg!(unix) && e.raw_os_error() == Some(ETXTBSY) && attempt < 10 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(20 * attempt));
            }
            result => return result,
        }
    }
}
