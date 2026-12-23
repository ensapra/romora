//! Running a `handoff.json` command (SPEC §5) and reading its answer. The answer codes are
//! the same on every platform; only how a command reaches the game differs, so that part is
//! behind `Runner` (desktop: a process; Android: an intent the game answers).

use std::path::Path;

/// Whether the game reads (`import`) or writes (`export`) the command's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
}

/// One command to run.
#[derive(Debug, Clone)]
pub struct Call<'a> {
    /// The command's arguments, placeholders not filled yet.
    pub command: &'a [String],
    pub file: Option<(&'a Path, Access)>,
    pub rom: Option<&'a Path>,
    pub game: Option<&'a str>,
}

/// What the game answered.
#[cfg_attr(not(target_os = "android"), allow(dead_code))] // `Denied` and `from_android` are Android's
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Done; desktop stdout or the Android `info` extra.
    Done(String),
    /// Exit 2: nothing to export yet. Not an error.
    Nothing,
    /// Exit 3: this build doesn't do that.
    Unsupported,
    /// Exit 4: the file is wrong.
    BadFile(String),
    /// Exit 5 (`ready`): these `files` ids are missing.
    Missing(Vec<String>),
    /// Exit 6: the game (or another command) is still running. Nothing changed; try again
    /// once it has closed.
    Busy,
    /// Android: the player didn't allow Romora.
    Denied,
    Failed(String),
}

impl Outcome {
    /// A desktop exit code (None when the process was killed) and what it printed.
    #[cfg(not(target_os = "android"))]
    pub fn from_exit(code: Option<i32>, stdout: &str, stderr: &str) -> Self {
        let message = || {
            let text = stderr.trim();
            if text.is_empty() { format!("it stopped with code {}", code.map_or("none".into(), |c| c.to_string())) } else { text.chars().take(300).collect() }
        };
        match code {
            Some(0) => Outcome::Done(stdout.to_string()),
            Some(2) => Outcome::Nothing,
            Some(3) => Outcome::Unsupported,
            Some(4) => Outcome::BadFile(message()),
            Some(5) => Outcome::Missing(missing_ids(stdout)),
            Some(6) => Outcome::Busy,
            _ => Outcome::Failed(message()),
        }
    }

    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    /// An Android activity result (`RESULT_OK` = -1, `RESULT_CANCELED` = 0,
    /// `RESULT_FIRST_USER` = 1) and its extras.
    pub fn from_android(code: i32, info: Option<String>, error: Option<String>, missing: Vec<String>) -> Self {
        let error = || error.clone().unwrap_or_else(|| format!("it answered {code}"));
        match code {
            -1 => Outcome::Done(info.unwrap_or_default()),
            0 => Outcome::Denied,
            3 => Outcome::Nothing,
            4 => Outcome::Unsupported,
            5 => Outcome::BadFile(error()),
            6 => Outcome::Missing(missing),
            7 => Outcome::Busy,
            _ => Outcome::Failed(error()),
        }
    }
}

#[cfg(not(target_os = "android"))]
fn missing_ids(stdout: &str) -> Vec<String> {
    serde_json::from_str::<serde_json::Value>(stdout.trim())
        .ok()
        .and_then(|v| v["missing"].as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

/// Runs commands for one installed game or emulator.
pub trait Runner {
    fn run(&self, call: &Call) -> Result<Outcome, String>;
}

/// Desktop: `launch.program` with the command's arguments only, no shell, no window, at most
/// 60 seconds (SPEC §5).
#[cfg(not(target_os = "android"))]
pub struct Desktop {
    pub program: std::path::PathBuf,
    /// Environment the program needs to run at all (an unpacked AppImage's).
    pub env: Vec<(String, String)>,
}

#[cfg(not(target_os = "android"))]
impl Runner for Desktop {
    fn run(&self, call: &Call) -> Result<Outcome, String> {
        use std::io::Read;
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};

        let file = call.file.map(|(p, _)| p.to_string_lossy().into_owned());
        let rom = call.rom.map(|p| p.to_string_lossy().into_owned());
        let args = super::manifest::fill(call.command, &super::manifest::Values { rom: rom.as_deref(), file: file.as_deref(), game: call.game })?;
        let mut command = Command::new(&self.program);
        command
            .args(&args)
            .current_dir(self.program.parent().unwrap_or(Path::new(".")))
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .env("HANDOFF", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = command.spawn().map_err(|e| format!("Could not start {}: {e}", self.program.display()))?;
        let read = |pipe: Option<Box<dyn Read + Send>>| {
            std::thread::spawn(move || {
                let mut text = String::new();
                if let Some(pipe) = pipe {
                    let _ = pipe.take(1024 * 1024).read_to_string(&mut text);
                }
                text
            })
        };
        let stdout = read(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
        let stderr = read(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break status;
            }
            if started.elapsed() > Duration::from_secs(60) {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(Outcome::Failed("it took longer than 60 seconds".into()));
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let (out, err) = (stdout.join().unwrap_or_default(), stderr.join().unwrap_or_default());
        Ok(Outcome::from_exit(status.code(), &out, &err))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_exit_codes_follow_the_spec() {
        assert_eq!(Outcome::from_exit(Some(0), "{}", ""), Outcome::Done("{}".into()));
        assert_eq!(Outcome::from_exit(Some(2), "", ""), Outcome::Nothing);
        assert_eq!(Outcome::from_exit(Some(3), "", ""), Outcome::Unsupported);
        assert_eq!(Outcome::from_exit(Some(4), "", "bad bios"), Outcome::BadFile("bad bios".into()));
        assert_eq!(Outcome::from_exit(Some(5), r#"{"missing": ["bios", 3]}"#, ""), Outcome::Missing(vec!["bios".into()]));
        assert_eq!(Outcome::from_exit(Some(6), "", ""), Outcome::Busy);
        assert!(matches!(Outcome::from_exit(Some(1), "", ""), Outcome::Failed(_)));
        assert!(matches!(Outcome::from_exit(None, "", ""), Outcome::Failed(_)));
    }

    #[test]
    fn android_results_follow_the_spec() {
        assert_eq!(Outcome::from_android(-1, Some("{}".into()), None, vec![]), Outcome::Done("{}".into()));
        assert_eq!(Outcome::from_android(0, None, None, vec![]), Outcome::Denied);
        assert_eq!(Outcome::from_android(3, None, None, vec![]), Outcome::Nothing);
        assert_eq!(Outcome::from_android(4, None, None, vec![]), Outcome::Unsupported);
        assert_eq!(Outcome::from_android(5, None, Some("wrong".into()), vec![]), Outcome::BadFile("wrong".into()));
        assert_eq!(Outcome::from_android(6, None, None, vec!["keys".into()]), Outcome::Missing(vec!["keys".into()]));
        assert_eq!(Outcome::from_android(7, None, None, vec![]), Outcome::Busy);
        assert!(matches!(Outcome::from_android(2, None, None, vec![]), Outcome::Failed(_)));
    }

    #[cfg(unix)]
    #[test]
    fn desktop_runner_fills_the_file_and_reads_the_exit_code() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("romora-handoff-cmd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let program = d.join("game");
        std::fs::write(&program, "#!/bin/sh\n[ \"$HANDOFF\" = 1 ] || exit 9\nprintf saves > \"$2\"\nexit 0\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
        let out = d.join("out.zip");
        let command = vec!["--export-saves".to_string(), "{file}".to_string()];
        let outcome = Desktop { program, env: vec![] }.run(&Call { command: &command, file: Some((&out, Access::Write)), rom: None, game: None }).unwrap();
        assert_eq!(outcome, Outcome::Done(String::new()));
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "saves");
        std::fs::remove_dir_all(d).ok();
    }
}
