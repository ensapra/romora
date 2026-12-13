//! "Report a bug": turns the player's description, system details and the recent log into
//! a GitHub issue on Romora's repository.
//!
//! Everything that leaves the device goes through [`Scrubber`] first, and the player sees
//! the exact title and text before anything is sent. Signed in with GitHub, the issue is
//! filed with their account; otherwise the report is saved to a file and GitHub's new
//! issue page opens with the text filled in.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex_lite::{Captures, Regex};
use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Manager, State};

use crate::config::{LibrarySource, SaveTarget};
use crate::library::Library;
use crate::favourites::{OWNER, REPO, Favourites};
use crate::storage::Place;

/// Label put on every in-app report; also set by `.github/ISSUE_TEMPLATE/in-app-report.md`
/// and by the `issue-labels` workflow for reports from accounts that can't set labels.
pub const LABEL: &str = "in-app report";
/// Hidden marker at the top of every report, so the workflow can find them.
pub const MARKER: &str = "<!-- romora-in-app-report -->";
/// GitHub refuses issue bodies over 65,536 characters; stay well under.
const MAX_BODY: usize = 60_000;
/// How much of the log is read before trimming to fit.
const LOG_BYTES: usize = 200_000;
/// Browsers and GitHub cope with new-issue links up to about 8 KB.
const MAX_URL: usize = 7_500;
const MAX_TITLE: usize = 200;

// ---------------------------------------------------------------------------
// Scrubbing

/// Names of values that are secret: `access_token`, `password`, `api_key`, `Authorization`...
macro_rules! secret_key {
    () => {
        "[a-z_-]*(?:token|password|passwd|secret|api[_-]?key|apikey|authorization|passphrase|device_code)"
    };
}

/// Rules applied even when a line is written to the log: tokens and passwords.
fn token_rules() -> &'static [(Regex, &'static str)] {
    static RULES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    RULES.get_or_init(|| {
        [
            // GitHub tokens: classic, fine-grained, app and OAuth.
            (r"\bgithub_pat_[A-Za-z0-9_]{20,}", "<github token>"),
            (r"\bgh[pousr]_[A-Za-z0-9]{20,}", "<github token>"),
            // JWTs, which RomM uses for access and refresh tokens.
            (r"\beyJ[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]*", "<token>"),
            // Authorization header values.
            (r"(?i)\b(bearer|basic)(\s+)[A-Za-z0-9\-._~+/]{8,}=*", "$1$2<redacted>"),
            // key=value, key: value and "key": "value" for anything secret-looking.
            (concat!(r#"(?i)("?"#, secret_key!(), r#""?\s*[:=]\s*")[^"]*""#), "$1<redacted>\""),
            (concat!(r#"(?i)("?"#, secret_key!(), r#""?\s*[:=]\s*')[^']*'"#), "$1<redacted>'"),
            (
                concat!(r#"(?i)("?"#, secret_key!(), r#""?\s*[:=]\s*)(?:(?:bearer|basic)\s+)?(?:<redacted>|[^\s&,;"'}<]+)"#),
                "$1<redacted>",
            ),
            // user:password@ inside any address.
            (r"(?i)\b([a-z][a-z0-9+.-]*://)[^/\s:@]+(?::[^/\s@]*)?@", "$1<redacted>@"),
        ]
        .into_iter()
        .map(|(re, to)| (Regex::new(re).expect("valid rule"), to))
        .collect()
    })
}

/// Masks tokens and passwords in one log line.
pub fn mask_tokens(text: &str) -> String {
    let mut out = text.to_string();
    for (re, to) in token_rules() {
        out = re.replace_all(&out, *to).into_owned();
    }
    out
}

/// Hosts whose addresses are kept in a report: they are public and help with debugging.
fn public_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    ["github.com", "githubusercontent.com", "libretro.com"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

/// Rules applied to a report on top of [`token_rules`]: private addresses, emails, home
/// folders and IP addresses.
fn privacy_rules() -> &'static [(Regex, &'static str)] {
    static RULES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    RULES.get_or_init(|| {
        [
            (r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}", "<email>"),
            // Home folders on Windows (also with doubled or forward slashes), Linux and macOS.
            (r#"(?i)\b[a-z]:(?:\\+|/)users(?:\\+|/)[^\\/\s"'<>|:*?]+"#, "~"),
            (r#"/home/[^/\s"'<>]+"#, "~"),
            (r#"/Users/[^/\s"'<>]+"#, "~"),
            (r"\b(?:\d{1,3}\.){3}\d{1,3}\b", "<ip>"),
        ]
        .into_iter()
        .map(|(re, to)| (Regex::new(re).expect("valid rule"), to))
        .collect()
    })
}

fn url_rule() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?i)\b(?:https?|wss?)://[^\s"'<>()\[\]`]+"#).expect("valid rule"))
}

/// Removes secrets and personal details from text before it leaves the device.
///
/// Known values (RomM addresses, user names, tokens, chosen folders) are replaced first,
/// then patterns: tokens, addresses of anything but GitHub and libretro, emails, home
/// folders and IP addresses. Scrubbing scrubbed text changes nothing.
#[derive(Default)]
pub struct Scrubber {
    known: Vec<(Regex, String, usize)>,
}

impl Scrubber {
    /// Replaces every appearance of `value` (ignoring case) with `label`. Values under three
    /// characters are skipped, since they would match inside ordinary words.
    pub fn known(mut self, value: &str, label: &str) -> Self {
        let value = value.trim();
        if value.chars().count() < 3 {
            return self;
        }
        let word = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        let mut pattern = format!("(?i){}", regex_lite::escape(value));
        // Names get word edges so "pau" doesn't eat "pause"; paths and tokens don't need them.
        if word(value.chars().next()) && word(value.chars().last()) {
            pattern = format!(r"(?i)\b{}\b", regex_lite::escape(value));
        }
        if let Ok(re) = Regex::new(&pattern) {
            self.known.push((re, label.to_string(), value.len()));
        }
        self
    }

    /// A folder, also as it appears with forward or doubled backslashes.
    pub fn folder(self, path: &Path, label: &str) -> Self {
        let p = path.to_string_lossy().trim_end_matches(['/', '\\']).to_string();
        if p.len() < 4 {
            return self;
        }
        self.known(&p.replace('\\', "\\\\"), label).known(&p.replace('\\', "/"), label).known(&p, label)
    }

    /// A RomM (or other private) address, and its host on its own.
    pub fn address(self, url: &str, label: &str) -> Self {
        let url = url.trim().trim_end_matches('/');
        let host = url.split("://").nth(1).unwrap_or(url).split(['/', ':', '?']).next().unwrap_or("");
        self.known(url, label).known(host, label)
    }

    pub fn scrub(&self, text: &str) -> String {
        let mut known: Vec<&(Regex, String, usize)> = self.known.iter().collect();
        // Longest first, so a folder inside another folder keeps the more specific label.
        known.sort_by(|a, b| b.2.cmp(&a.2));
        let mut out = text.to_string();
        for (re, label, _) in known {
            out = re.replace_all(&out, label.as_str()).into_owned();
        }
        out = url_rule()
            .replace_all(&out, |c: &Captures| {
                let url = &c[0];
                let authority = url.split("://").nth(1).unwrap_or("").split(['/', '?', '#']).next().unwrap_or("");
                let host = authority.rsplit('@').next().unwrap_or("").split(':').next().unwrap_or("");
                if public_host(host) { url.to_string() } else { "<address>".to_string() }
            })
            .into_owned();
        out = mask_tokens(&out);
        for (re, to) in privacy_rules() {
            out = re.replace_all(&out, *to).into_owned();
        }
        out
    }
}

/// A scrubber that knows this device's sign-ins, servers and folders.
fn scrubber(app: &AppHandle) -> Scrubber {
    let paths = app.path();
    let mut s = Scrubber::default();
    if let Ok(dir) = paths.app_config_dir() {
        let cfg = app.state::<Library>().config();
        let romm = [match &cfg.source {
            Some(LibrarySource::Romm(a)) => Some(a),
            _ => None,
        }, cfg.romm.as_ref()];
        for a in romm.into_iter().flatten() {
            s = s
                .address(&a.url, "<romm server>")
                .known(&a.username, "<romm user>")
                .known(&a.access_token, "<token>")
                .known(&a.refresh_token, "<token>");
        }
        // RetroAchievements sign-in (see `achievements`), read as plain JSON.
        if let Some(ra) = std::fs::read_to_string(dir.join("retroachievements.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        {
            let field = |k: &str| ra[k].as_str().unwrap_or_default().to_string();
            s = s
                .known(&field("user"), "<retroachievements user>")
                .known(&field("api_key"), "<token>")
                .known(&field("token"), "<token>");
        }
        if let Some(LibrarySource::Local { path }) = &cfg.source {
            s = s.folder(path, "<games folder>");
        }
        if let Some((_, token)) = app.state::<Favourites>().account().ok() {
            s = s.known(&token, "<github token>");
        }
    }
    let lib = app.state::<Library>();
    for (place, label) in [
        (Place::Roms, "<downloads folder>"),
        (Place::Saves, "<saves folder>"),
        (Place::Emulators, "<emulators folder>"),
        (Place::Recomps, "<recomps folder>"),
    ] {
        s = s.folder(&lib.folder(place), label);
    }
    if let Ok(home) = paths.home_dir() {
        if let Some(user) = home.file_name().map(|n| n.to_string_lossy().into_owned()) {
            s = s.folder(&home, "~").known(&user, "<user>");
        }
    }
    s
}

// ---------------------------------------------------------------------------
// The report

/// Facts about this device that help with a bug, none of them personal.
#[derive(Debug, Clone, Serialize)]
pub struct SystemInfo {
    pub app_version: String,
    pub os: String,
    pub arch: String,
    /// "RomM" or "Folder", or none before setup.
    pub library: Option<String>,
    pub saves: String,
    /// Installed recomps and emulators with their versions.
    pub installed: Vec<String>,
}

impl SystemInfo {
    fn table(&self) -> String {
        let rows = [
            ("Romora", self.app_version.clone()),
            ("System", format!("{} ({})", self.os, self.arch)),
            ("Library", self.library.clone().unwrap_or_else(|| "Not set up".into())),
            ("Saves", self.saves.clone()),
            (
                "Installed",
                if self.installed.is_empty() { "Nothing yet".into() } else { self.installed.join(", ") },
            ),
        ];
        let mut out = String::from("| | |\n| --- | --- |\n");
        for (k, v) in rows {
            out.push_str(&format!("| {k} | {} |\n", v.replace('|', "\\|").replace('\n', " ")));
        }
        out
    }
}

fn system_info(app: &AppHandle) -> SystemInfo {
    let info = os_info::get();
    let cfg = app.state::<Library>().config();
    let library = cfg.source.as_ref().map(|s| match s {
        LibrarySource::Romm(_) => "RomM".to_string(),
        LibrarySource::Local { .. } => "Folder".to_string(),
        LibrarySource::SafFolder { .. } => "Android folder".to_string(),
    });
    let romm = matches!(cfg.source, Some(LibrarySource::Romm(_))) || cfg.romm.is_some();
    let saves = match (cfg.save_target, romm) {
        (SaveTarget::Romm, true) => format!("Synced with RomM, conflicts: {:?}", cfg.settings.conflict_policy),
        _ => "This device only".to_string(),
    };
    let mut installed: Vec<String> = crate::apps::installed_apps(app.clone())
        .unwrap_or_default()
        .into_iter()
        .map(|i| format!("{} {}", i.id, i.version))
        .collect();
    installed.sort();
    SystemInfo {
        app_version: app.package_info().version.to_string(),
        os: format!("{} {}", info.os_type(), info.version()),
        arch: std::env::consts::ARCH.to_string(),
        library,
        saves,
        installed,
    }
}

/// What the player typed in the form.
#[derive(Debug, Clone, Default)]
pub struct Draft {
    pub title: String,
    pub description: String,
    pub steps: String,
}

/// A code fence longer than any run of backticks in `text`, so logs can't close it early.
fn fence(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    "`".repeat((longest + 1).max(3))
}

/// The last lines of `text` that fit in `max` bytes, starting at a line.
fn tail(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut start = text.len() - max;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    match text[start..].find('\n') {
        Some(i) => &text[start + i + 1..],
        None => &text[start..],
    }
}

/// The issue title: trimmed, one line, not too long.
pub fn issue_title(draft: &Draft) -> Result<String, String> {
    let title: String = draft.title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Err("Add a short title".into());
    }
    Ok(title.chars().take(MAX_TITLE).collect())
}

/// The issue text. `logs` is already scrubbed; it is trimmed from the start to fit.
/// Also returns how many log lines made it in.
pub fn issue_body(draft: &Draft, sys: &SystemInfo, logs: Option<&str>) -> (String, usize) {
    let mut body = format!("{MARKER}\n### What happened\n\n{}\n\n", draft.description.trim());
    if !draft.steps.trim().is_empty() {
        body.push_str(&format!("### Steps to reproduce\n\n{}\n\n", draft.steps.trim()));
    }
    body.push_str(&format!("### System\n\n{}\n", sys.table()));
    let mut lines = 0;
    let footer = "\n_Sent from Romora's bug report. Passwords, tokens, server addresses, user names and \
                  home folders were removed before sending._\n";
    if let Some(logs) = logs.map(str::trim_end).filter(|l| !l.is_empty()) {
        // Room for the wrapper (summary, fences) and the footer.
        let room = MAX_BODY.saturating_sub(body.len() + footer.len() + 200);
        let logs = tail(logs, room);
        let f = fence(logs);
        lines = logs.lines().count();
        body.push_str(&format!(
            "\n<details><summary>Log (last {lines} lines)</summary>\n\n{f}text\n{logs}\n{f}\n\n</details>\n"
        ));
    }
    body.push_str(footer);
    (body, lines)
}

/// Percent-encodes a query value.
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// GitHub's new-issue page filled with `title` and the report without its log, which is
/// too long for a link. `note` says where the full report is. Long descriptions are cut
/// to keep the link working; the file always has everything.
pub fn new_issue_url(title: &str, body: &str, note: &str) -> String {
    let short = match body.find("\n<details>") {
        Some(i) => format!("{}\n{note}\n", &body[..i]),
        None => format!("{body}\n{note}\n"),
    };
    let base = format!(
        "https://github.com/{OWNER}/{REPO}/issues/new?template=in-app-report.md&title={}&body=",
        encode(title)
    );
    let mut text = short.as_str();
    let mut cut = false;
    while base.len() + encode(text).len() > MAX_URL && !text.is_empty() {
        let mut end = text.len() * 3 / 4;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text = &text[..end];
        cut = true;
    }
    if cut {
        format!("{base}{}", encode(&format!("{text}…\n\n{note}\n")))
    } else {
        format!("{base}{}", encode(text))
    }
}

/// Where saved reports go: Downloads on computers, else Romora's data folder.
fn reports_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let paths = app.path();
    if cfg!(desktop) {
        if let Ok(d) = paths.download_dir() {
            return Ok(d);
        }
    }
    paths.app_data_dir().map(|d| d.join("reports")).map_err(|e| e.to_string())
}

fn log_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_log_dir().ok()
}

// ---------------------------------------------------------------------------
// Commands

#[derive(Serialize)]
pub struct Preview {
    /// Exactly what will be sent.
    pub title: String,
    pub body: String,
    /// Lines of log included.
    pub log_lines: usize,
    /// GitHub account the issue would be filed with; none means the browser is used.
    pub login: Option<String>,
}

/// Builds the report the player is about to send, scrubbed, for them to read first.
#[tauri::command]
pub fn bug_report_preview(
    app: AppHandle,
    scores: State<'_, Favourites>,
    title: String,
    description: String,
    steps: String,
    include_logs: bool,
) -> Result<Preview, String> {
    let s = scrubber(&app);
    let draft = Draft {
        title: s.scrub(&title),
        description: s.scrub(&description),
        steps: s.scrub(&steps),
    };
    let title = issue_title(&draft)?;
    if draft.description.trim().is_empty() {
        return Err("Say what went wrong".into());
    }
    let sys = system_info(&app);
    let logs = include_logs
        .then(|| log_dir(&app))
        .flatten()
        .map(|d| {
            let mut text = crate::logging::recent(&d, LOG_BYTES);
            // Container builds: what the device logged up to now (contained apps log as Romora).
            if let Some(device) = crate::platform::container::device_log(&app) {
                text.push_str("\n--- device log ---\n");
                text.push_str(&device);
            }
            s.scrub(&text)
        });
    let (body, log_lines) = issue_body(&draft, &sys, logs.as_deref());
    let body = s.scrub(&body);
    Ok(Preview { title, body, log_lines, login: scores.account().ok().map(|(login, _)| login) })
}

#[derive(Serialize)]
pub struct Sent {
    pub number: u64,
    pub url: String,
}

/// Files the previewed report as an issue with the player's GitHub account. The text is
/// scrubbed again, which leaves an already scrubbed preview unchanged.
#[tauri::command]
pub async fn bug_report_send(app: AppHandle, title: String, body: String) -> Result<Sent, String> {
    let (_, token) = app.state::<Favourites>().account()?;
    let s = scrubber(&app);
    let (title, body) = (s.scrub(&title), s.scrub(&body));
    let url = format!("https://api.github.com/repos/{OWNER}/{REPO}/issues");
    let r = crate::romm::http()
        .post(url)
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .json(&json!({ "title": title, "body": body, "labels": [LABEL] }))
        .send()
        .await
        .map_err(|e| {
            log::warn!("bug report: could not reach GitHub: {e}");
            format!("Could not reach GitHub: {e}")
        })?;
    let status = r.status();
    if !status.is_success() {
        log::warn!("bug report: GitHub answered {status}");
        return Err(match status.as_u16() {
            401 => "Your GitHub sign-in has expired. Sign in again in Settings › GitHub, or open the report in your browser.".into(),
            403 | 404 => "Romora's GitHub app isn't allowed to file issues yet. Open the report in your browser instead.".into(),
            410 => "Issues are turned off for Romora's repository.".into(),
            _ => format!("GitHub refused the report ({status}). Open it in your browser instead."),
        });
    }
    let v: serde_json::Value = r.json().await.map_err(|e| e.to_string())?;
    let sent = Sent {
        number: v["number"].as_u64().unwrap_or_default(),
        url: v["html_url"].as_str().unwrap_or_default().to_string(),
    };
    log::info!("bug report: filed as issue #{}", sent.number);
    Ok(sent)
}

#[derive(Serialize)]
pub struct Fallback {
    /// GitHub's new-issue page, filled in except for the log.
    pub url: String,
    /// The whole report, log included.
    pub file: String,
}

/// Saves the whole report to a file and returns a filled-in new-issue link, for players
/// not signed in with GitHub (or when sending failed).
#[tauri::command]
pub fn bug_report_fallback(app: AppHandle, title: String, body: String) -> Result<Fallback, String> {
    let s = scrubber(&app);
    let (title, body) = (s.scrub(&title), s.scrub(&body));
    let dir = reports_dir(&app)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    let stamp = crate::logging::timestamp(crate::favourites::now_ms());
    let name = format!("romora-bug-report-{}.txt", stamp[..19].replace([':', 'T'], "-"));
    let path = dir.join(&name);
    std::fs::write(&path, format!("{title}\n\n{body}")).map_err(|e| format!("Could not save the report: {e}"))?;
    let note = format!(
        "**Log:** the full report is on the clipboard and saved as `{name}`. \
         Paste it here or drag the file in."
    );
    log::info!("bug report: saved for the browser");
    Ok(Fallback { url: new_issue_url(&title, &body, &note), file: path.to_string_lossy().into_owned() })
}

/// Opens the folder that holds saved reports.
#[tauri::command]
pub fn open_bug_report_folder(app: AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = reports_dir(&app)?;
    app.opener().open_path(dir.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sys() -> SystemInfo {
        SystemInfo {
            app_version: "0.3.0".into(),
            os: "Windows 11".into(),
            arch: "x86_64".into(),
            library: Some("RomM".into()),
            saves: "This device only".into(),
            installed: vec!["duckstation v0.1-9226".into()],
        }
    }

    #[test]
    fn masks_tokens_in_log_lines() {
        let cases = [
            ("Authorization: Bearer abcDEF123456789", "Authorization: <redacted>"),
            ("used ghp_0123456789abcdefghijABCDEFGHIJ", "used <github token>"),
            ("got github_pat_11AAAAAAA0123456789_abcdefghijk", "got <github token>"),
            (
                "token eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJwYXUifQ.c2lnbmF0dXJl",
                "token <token>",
            ),
            (r#"{"access_token":"abc.def","refresh_token": "xyz"}"#, r#"{"access_token":"<redacted>","refresh_token": "<redacted>"}"#),
            ("password=hunter22&user=a", "password=<redacted>&user=a"),
            ("api_key: 1234abcd", "api_key: <redacted>"),
            ("https://pau:secret@github.com/x", "https://<redacted>@github.com/x"),
        ];
        for (input, want) in cases {
            assert_eq!(mask_tokens(input), want, "{input}");
        }
    }

    #[test]
    fn scrubs_known_values_addresses_and_homes() {
        let s = Scrubber::default()
            .address("https://romm.example.net:8443/", "<romm server>")
            .known("pau", "<romm user>")
            .folder(Path::new(r"D:\Games\Pau ROMs"), "<games folder>")
            .folder(Path::new(r"C:\Users\pauso"), "~")
            .known("pauso", "<user>");
        let text = "GET https://romm.example.net:8443/api/roms failed for pau (pause)\n\
                    host romm.example.net\n\
                    file D:\\Games\\Pau ROMs\\psx\\game.chd and D:/Games/Pau ROMs/n64\n\
                    json \"C:\\\\Users\\\\pauso\\\\AppData\"\n\
                    other C:\\Users\\someone\\x and /home/alex/.config and /Users/sam/Library\n\
                    from 192.168.1.20 mail me@example.com\n\
                    see https://github.com/ensapra/romora/issues and http://10.0.0.5:8080/x\n\
                    thumb https://thumbnails.libretro.com/Sony.png";
        let out = s.scrub(text);
        assert_eq!(
            out,
            "GET <romm server>/api/roms failed for <romm user> (pause)\n\
             host <romm server>\n\
             file <games folder>\\psx\\game.chd and <games folder>/n64\n\
             json \"~\\\\AppData\"\n\
             other ~\\x and ~/.config and ~/Library\n\
             from <ip> mail <email>\n\
             see https://github.com/ensapra/romora/issues and <address>\n\
             thumb https://thumbnails.libretro.com/Sony.png"
        );
        assert_eq!(s.scrub(&out), out, "scrubbing twice changes nothing");
    }

    #[test]
    fn short_values_are_not_used() {
        let s = Scrubber::default().known("ab", "<x>").folder(Path::new("/"), "<root>");
        assert_eq!(s.scrub("abc /tmp"), "abc /tmp");
    }

    #[test]
    fn body_has_marker_sections_and_fenced_log() {
        let draft = Draft { title: "t".into(), description: "It crashed".into(), steps: "1. Open".into() };
        let (body, lines) = issue_body(&draft, &sys(), Some("line 1\nhas ``` inside\n"));
        assert_eq!(lines, 2);
        assert!(body.starts_with(MARKER));
        assert!(body.contains("### What happened\n\nIt crashed"));
        assert!(body.contains("### Steps to reproduce\n\n1. Open"));
        assert!(body.contains("| Romora | 0.3.0 |"));
        assert!(body.contains("| Installed | duckstation v0.1-9226 |"));
        assert!(body.contains("<summary>Log (last 2 lines)</summary>"));
        assert!(body.contains("````text\nline 1\nhas ``` inside\n````"));

        let (no_steps, _) = issue_body(&Draft { steps: "  ".into(), ..draft.clone() }, &sys(), None);
        assert!(!no_steps.contains("Steps to reproduce"));
        assert!(!no_steps.contains("<details>"));
    }

    #[test]
    fn long_logs_are_cut_from_the_start() {
        let draft = Draft { title: "t".into(), description: "d".into(), steps: String::new() };
        let logs: String = (0..20_000).map(|i| format!("line {i}\n")).collect();
        let (body, _) = issue_body(&draft, &sys(), Some(&logs));
        assert!(body.len() <= MAX_BODY);
        assert!(body.contains("line 19999\n"));
        assert!(!body.contains("line 0\n"));
    }

    #[test]
    fn titles_are_one_line_and_required() {
        let t = |s: &str| issue_title(&Draft { title: s.into(), ..Default::default() });
        assert_eq!(t("  Crash \n on  start ").unwrap(), "Crash on start");
        assert!(t("   ").is_err());
        assert_eq!(t(&"a".repeat(500)).unwrap().len(), MAX_TITLE);
    }

    #[test]
    fn new_issue_link_leaves_the_log_out_and_stays_short() {
        let draft = Draft { title: "t".into(), description: "Crash & burn".into(), steps: String::new() };
        let (body, _) = issue_body(&draft, &sys(), Some("secret-free log line\n"));
        let url = new_issue_url("Crash on start", &body, "NOTE");
        assert!(url.starts_with(
            "https://github.com/ensapra/romora/issues/new?template=in-app-report.md&title=Crash%20on%20start&body="
        ));
        assert!(url.contains("Crash%20%26%20burn"));
        assert!(url.contains("NOTE"));
        assert!(!url.contains("secret-free"));

        let long = Draft { description: "x".repeat(20_000), ..draft };
        let url = new_issue_url("t", &issue_body(&long, &sys(), None).0, "NOTE");
        assert!(url.len() <= MAX_URL);
        assert!(url.ends_with(&encode("…\n\nNOTE\n")));
    }
}
