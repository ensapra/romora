//! Desktop process service assembled from focused process helpers.

use super::spec;

#[path = "setup.rs"]
mod setup;
#[path = "cpu.rs"]
mod cpu;
#[path = "native.rs"]
mod native;
#[path = "left_running.rs"]
mod left_running;

pub(super) use setup::run_setup;
pub(super) use native::run_and_wait;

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
        let result = setup::run_setup_with_limits(&command, std::time::Duration::from_secs(5), std::time::Duration::from_millis(500));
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
        assert!(setup::run_setup_with_limits(&command, std::time::Duration::from_secs(1), std::time::Duration::from_millis(30)).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn wrong_input_nonzero_exit_fails_promptly_with_reason() {
        for with_done in [false, true] {
            let (root, mut command, marker) = fixture("#!/bin/sh\ni=0; while [ $i -lt 200 ]; do echo filler; i=$((i+1)); done\necho 'wrong-input rom-file Bad checksum' >&2\nexit 1\n", None);
            if with_done { command.completion = Some(crate::recomp::Completion { markers: vec![(marker, None)] }); }
            let error = setup::run_setup_with_limits(&command, std::time::Duration::from_secs(1), std::time::Duration::from_millis(100)).unwrap_err();
            assert!(error.contains("wrong-input rom-file Bad checksum"), "{error}");
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[test]
    fn already_built_shortcuts_with_stale_markers() {
        let (root, mut command, marker) = fixture("#!/bin/sh\necho 'progress 1 Already built'\nexit 0\n", Some(b"old"));
        command.completion = Some(crate::recomp::Completion { markers: vec![(marker, crate::recomp::MarkerStamp::read(&root.join("done.bin")).unwrap())] });
        assert!(setup::run_setup_with_limits(&command, std::time::Duration::from_secs(1), std::time::Duration::from_millis(30)).is_ok());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn ordinary_text_containing_already_built_is_not_a_shortcut() {
        let (root, mut command, marker) = fixture("#!/bin/sh\necho 'The game is not already built'\nexit 0\n", Some(b"old"));
        command.completion = Some(crate::recomp::Completion { markers: vec![(marker.clone(), crate::recomp::MarkerStamp::read(&marker).unwrap())] });
        let error = setup::run_setup_with_limits(&command, std::time::Duration::from_secs(1), std::time::Duration::from_millis(30)).unwrap_err();
        assert!(error.contains("without rewriting"), "{error}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn successful_exit_without_builder_or_fresh_marker_fails_promptly() {
        let (root, mut command, marker) = fixture("#!/bin/sh\necho setup-done\nexit 0\n", Some(b"stale"));
        command.completion = Some(crate::recomp::Completion { markers: vec![(marker.clone(), crate::recomp::MarkerStamp::read(&marker).unwrap())] });
        let error = setup::run_setup_with_limits(&command, std::time::Duration::from_secs(2), std::time::Duration::from_millis(30)).unwrap_err();
        assert!(error.contains("without rewriting"), "{error}");
        assert!(error.contains("setup-done"), "{error}");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stale_marker_times_out_and_rewritten_marker_completes() {
        let (root, mut command, marker) = fixture("#!/bin/sh\nsleep 1\nexit 0\n", Some(b"old"));
        command.completion = Some(crate::recomp::Completion { markers: vec![(marker.clone(), crate::recomp::MarkerStamp::read(&marker).unwrap())] });
        let error = setup::run_setup_with_limits(&command, std::time::Duration::from_millis(250), std::time::Duration::from_millis(30)).unwrap_err();
        assert!(error.contains("no progress"), "{error}");
        std::fs::write(&command.program, "#!/bin/sh\nprintf new > \"$MARKER\"\nexit 0\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&command.program, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(setup::run_setup_with_limits(&command, std::time::Duration::from_secs(1), std::time::Duration::from_millis(30)).is_ok());
        assert_eq!(std::fs::read(marker).unwrap(), b"new");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn inherited_pipe_does_not_block_marker_completion() {
        // The helper writes the marker in one step (rename), so completion, which fires as soon
        // as the marker appears, can't see it half written (seen on macOS CI as an empty read).
        let (root, mut command, marker) = fixture("#!/bin/sh\n(sleep 0.3; echo helper-still-alive; printf done > \"$MARKER.tmp\"; mv \"$MARKER.tmp\" \"$MARKER\") &\nexit 0\n", None);
        command.completion = Some(crate::recomp::Completion { markers: vec![(marker.clone(), None)] });
        assert!(setup::run_setup_with_limits(&command, std::time::Duration::from_secs(2), std::time::Duration::from_millis(100)).is_ok());
        assert_eq!(std::fs::read(marker).unwrap(), b"done");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn descendant_cpu_activity_resets_inactivity_timer() {
        let (root, mut command, marker) = fixture("#!/bin/sh\n(s=0; while [ $s -lt 500000 ]; do s=$((s+1)); done; printf done > \"$MARKER\") &\nexit 0\n", None);
        command.completion = Some(crate::recomp::Completion { markers: vec![(marker.clone(), None)] });
        let result = setup::run_setup_with_limits(&command, std::time::Duration::from_millis(100), std::time::Duration::from_millis(30));
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(std::fs::read(marker).unwrap(), b"done");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn inactivity_timeout_stops_detached_setup_descendants() {
        let (root, mut command, marker) = fixture(
            "#!/bin/sh\n(sleep 0.5; printf leaked > \"$MARKER\") >/dev/null 2>&1 &\nsleep 5\n",
            None,
        );
        command.completion = Some(crate::recomp::Completion {
            markers: vec![(marker.clone(), None)],
        });
        let error = setup::run_setup_with_limits(
            &command,
            std::time::Duration::from_millis(150),
            std::time::Duration::from_millis(30),
        )
        .unwrap_err();
        assert!(error.contains("no progress"), "{error}");
        std::thread::sleep(std::time::Duration::from_millis(600));
        assert!(!marker.exists(), "detached setup process outlived timeout");
        std::fs::remove_dir_all(root).unwrap();
    }
}
