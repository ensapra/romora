//! CPU activity tracking for setup process trees on desktop platforms.

/// Sum user and system CPU ticks for the setup process group, including builders that
/// outlive the launcher child. The child is started in its own group above.
#[cfg(target_os = "linux")]
pub(super) struct CpuTracker;
#[cfg(target_os = "linux")]
impl CpuTracker {
    pub(super) fn new(_child: &std::process::Child, _group: u32) -> Self {
        Self
    }
    pub(super) fn sample(&mut self, _child: &std::process::Child, group: u32) -> Option<u64> {
        process_group_cpu_ticks(group)
    }
    pub(super) fn has_active(&self, _child: &std::process::Child, group: u32) -> bool {
        process_group_active(group)
    }
    pub(super) fn terminate(&mut self, child: &mut std::process::Child, group: u32) {
        unsafe extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        // Setup commands run in a dedicated process group, so also stop detached builders.
        unsafe { kill(-(group as i32), 9) };
        let _ = child.kill();
        let _ = child.wait();
    }
}
#[cfg(target_os = "linux")]
fn process_group_cpu_ticks(group: u32) -> Option<u64> {
    let mut total = 0u64;
    let mut found = false;
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        let pid = entry.file_name().to_string_lossy().parse::<u32>().ok();
        let Some(pid) = pid else { continue };
        let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
            continue;
        };
        let Some((_, tail)) = stat.rsplit_once(") ") else {
            continue;
        };
        let fields: Vec<&str> = tail.split_whitespace().collect();
        // tail begins at field 3 (state); pgrp is field 5, utime/stime are 14/15.
        if fields.get(2).and_then(|n| n.parse::<u32>().ok()) == Some(group) {
            let Some(ticks) = fields
                .get(11)
                .and_then(|n| n.parse::<u64>().ok())
                .zip(fields.get(12).and_then(|n| n.parse::<u64>().ok()))
            else {
                continue;
            };
            total = total.saturating_add(ticks.0).saturating_add(ticks.1);
            found = true;
        }
    }
    found.then_some(total)
}
#[cfg(target_os = "linux")]
fn process_group_active(group: u32) -> bool {
    std::fs::read_dir("/proc")
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
                return false;
            };
            stat.rsplit_once(") ")
                .and_then(|(_, tail)| tail.split_whitespace().nth(2))
                .and_then(|n| n.parse::<u32>().ok())
                == Some(group)
        })
}

#[cfg(windows)]
pub(super) struct CpuTracker {
    job: Option<isize>,
}
#[cfg(windows)]
impl CpuTracker {
    pub(super) fn new(child: &std::process::Child, _group: u32) -> Self {
        use std::os::windows::io::AsRawHandle;
        type Handle = *mut core::ffi::c_void;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateJobObjectW(attributes: Handle, name: *const u16) -> Handle;
            fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
            fn CloseHandle(handle: Handle) -> i32;
        }
        // SAFETY: CreateJobObjectW returns an owned handle, then assignment uses the live child process handle.
        let job = unsafe { CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()) };
        if job.is_null() {
            return Self { job: None };
        }
        let ok = unsafe { AssignProcessToJobObject(job, child.as_raw_handle().cast()) };
        if ok == 0 {
            unsafe {
                CloseHandle(job);
            }
            return Self { job: None };
        }
        Self {
            job: Some(job as isize),
        }
    }
    pub(super) fn sample(&mut self, _child: &std::process::Child, _group: u32) -> Option<u64> {
        #[repr(C)]
        struct Accounting {
            user: i64,
            kernel: i64,
            this_user: i64,
            this_kernel: i64,
            faults: u32,
            total: u32,
            active: u32,
            terminated: u32,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn QueryInformationJobObject(
                job: *mut core::ffi::c_void,
                class: u32,
                info: *mut core::ffi::c_void,
                size: u32,
                returned: *mut u32,
            ) -> i32;
        }
        let handle = self.job? as *mut core::ffi::c_void;
        let mut info = Accounting {
            user: 0,
            kernel: 0,
            this_user: 0,
            this_kernel: 0,
            faults: 0,
            total: 0,
            active: 0,
            terminated: 0,
        };
        // SAFETY: JobObjectBasicAccountingInformation is class 1; info has the documented layout and size.
        let ok = unsafe {
            QueryInformationJobObject(
                handle,
                1,
                (&mut info as *mut Accounting).cast(),
                std::mem::size_of::<Accounting>() as u32,
                std::ptr::null_mut(),
            )
        };
        (ok != 0).then_some(info.user as u64 + info.kernel as u64)
    }
    pub(super) fn has_active(&self, _child: &std::process::Child, _group: u32) -> bool {
        #[repr(C)]
        struct Accounting {
            user: i64,
            kernel: i64,
            this_user: i64,
            this_kernel: i64,
            faults: u32,
            total: u32,
            active: u32,
            terminated: u32,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn QueryInformationJobObject(
                job: *mut core::ffi::c_void,
                class: u32,
                info: *mut core::ffi::c_void,
                size: u32,
                returned: *mut u32,
            ) -> i32;
        }
        let Some(job) = self.job else { return false };
        let mut info = Accounting {
            user: 0,
            kernel: 0,
            this_user: 0,
            this_kernel: 0,
            faults: 0,
            total: 0,
            active: 0,
            terminated: 0,
        };
        // SAFETY: JobObjectBasicAccountingInformation uses this documented fixed layout.
        unsafe {
            QueryInformationJobObject(
                job as *mut core::ffi::c_void,
                1,
                (&mut info as *mut Accounting).cast(),
                std::mem::size_of::<Accounting>() as u32,
                std::ptr::null_mut(),
            ) != 0
                && info.active > 0
        }
    }
    pub(super) fn terminate(&mut self, child: &mut std::process::Child, _group: u32) {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn TerminateJobObject(job: *mut core::ffi::c_void, exit_code: u32) -> i32;
        }
        if let Some(job) = self.job {
            // SAFETY: `job` is the owned live job handle created in `new`.
            unsafe { TerminateJobObject(job as *mut core::ffi::c_void, 1) };
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}
#[cfg(windows)]
impl Drop for CpuTracker {
    fn drop(&mut self) {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CloseHandle(handle: *mut core::ffi::c_void) -> i32;
        }
        if let Some(job) = self.job {
            unsafe {
                CloseHandle(job as *mut core::ffi::c_void);
            }
        }
    }
}
#[cfg(not(any(target_os = "linux", windows)))]
pub(super) struct CpuTracker;
#[cfg(not(any(target_os = "linux", windows)))]
impl CpuTracker {
    pub(super) fn new(_child: &std::process::Child, _group: u32) -> Self {
        Self
    }
    pub(super) fn sample(&mut self, _child: &std::process::Child, _group: u32) -> Option<u64> {
        None
    }
    /// No CPU reading here (macOS), but a builder left running in the process group still
    /// counts as active, so preparation keeps waiting for its markers.
    pub(super) fn has_active(&self, _child: &std::process::Child, group: u32) -> bool {
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn kill(pid: i32, sig: i32) -> i32;
            }
            // Signal 0 only checks that some process in the group still exists.
            unsafe { kill(-(group as i32), 0) == 0 }
        }
        #[cfg(not(unix))]
        {
            let _ = group;
            false
        }
    }
    pub(super) fn terminate(&mut self, child: &mut std::process::Child, group: u32) {
        #[cfg(unix)]
        {
            unsafe extern "C" {
                fn kill(pid: i32, sig: i32) -> i32;
            }
            // Setup commands are launched in their own process group on Unix.
            unsafe { kill(-(group as i32), 9) };
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}
