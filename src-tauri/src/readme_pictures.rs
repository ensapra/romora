//! Pictures of a port or emulator for its info window, from its project's own README on GitHub:
//! the screenshots a project shows of itself. Badges, logos, icons and donation buttons are
//! left out. Only addresses are kept, and only for the session; the pictures themselves are
//! fetched by the window when shown.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use crate::locks::MutexExt;

/// The most pictures one README gives.
const MAX: usize = 10;
/// READMEs longer than this are read only this far.
const MAX_TEXT: usize = 512 * 1024;

static SEEN: Mutex<Option<HashMap<String, Vec<String>>>> = Mutex::new(None);

/// Pictures from the README of the catalog entry `id`, best (first shown) first.
#[tauri::command]
pub async fn app_pictures(id: String) -> Vec<String> {
    let Some(m) = crate::catalog::find(&id) else { return Vec::new() };
    let repo = m.source.repo.trim().to_string();
    // GitHub only: other forges serve their files elsewhere, each its own way.
    if m.source.gitlab || m.source.forge.is_some() || !valid_repo(&repo) {
        return Vec::new();
    }
    let known = SEEN.locked().as_ref().and_then(|s| s.get(&repo).cloned());
    if let Some(known) = known {
        return known;
    }
    let found = match readme(&repo).await {
        Some(text) => pictures(&repo, &text),
        None => Vec::new(),
    };
    SEEN.locked().get_or_insert_with(HashMap::new).insert(repo, found.clone());
    found
}

fn valid_repo(repo: &str) -> bool {
    let parts: Vec<&str> = repo.split('/').collect();
    parts.len() == 2
        && parts.iter().all(|p| !p.is_empty() && *p != "." && *p != ".." && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)))
}

async fn readme(repo: &str) -> Option<String> {
    let client = crate::http::client();
    for name in ["README.md", "readme.md", "Readme.md", "README.MD"] {
        let url = format!("https://raw.githubusercontent.com/{repo}/HEAD/{name}");
        let Ok(r) = client.get(&url).timeout(Duration::from_secs(10)).send().await else { return None };
        if !r.status().is_success() {
            continue;
        }
        let bytes = r.bytes().await.ok()?;
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(MAX_TEXT)]).into_owned();
        return Some(text);
    }
    None
}

/// The README's pictures worth showing, as https addresses, in the order they appear.
pub fn pictures(repo: &str, text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, found) in images(text) {
        if out.len() >= MAX {
            break;
        }
        if found.too_small() || unwanted(&found.alt) {
            continue;
        }
        let Some(url) = resolve(repo, &found.src) else { continue };
        if !unwanted(&url) && is_picture(&url) && !out.contains(&url) {
            out.push(url);
        }
    }
    out
}

#[derive(Debug, Default)]
struct Found {
    src: String,
    alt: String,
    width: Option<u32>,
    height: Option<u32>,
}

impl Found {
    /// Drawn small on purpose: an icon or a button, not a screenshot.
    fn too_small(&self) -> bool {
        self.width.is_some_and(|w| w < 200) || self.height.is_some_and(|h| h < 120)
    }
}

/// Every Markdown `![alt](src)` and HTML `<img src=…>`, in order of appearance.
fn images(text: &str) -> Vec<(usize, Found)> {
    let mut all: Vec<(usize, Found)> = Vec::new();
    let md = regex_lite::Regex::new(r#"!\[([^\]]*)\]\(\s*<?([^)\s>]+)>?(?:\s+"[^"]*")?\s*\)"#).expect("valid pattern");
    for c in md.captures_iter(text) {
        let at = c.get(0).map_or(0, |m| m.start());
        all.push((at, Found { src: c[2].to_string(), alt: c[1].to_string(), ..Default::default() }));
    }
    let tag = regex_lite::Regex::new(r"(?is)<img\b[^>]*>").expect("valid pattern");
    for m in tag.find_iter(text) {
        let t = m.as_str();
        let Some(src) = attr(t, "src") else { continue };
        let num = |name: &str| attr(t, name).and_then(|v| v.trim_end_matches("px").trim().parse::<u32>().ok());
        all.push((m.start(), Found { src, alt: attr(t, "alt").unwrap_or_default(), width: num("width"), height: num("height") }));
    }
    all.sort_by_key(|(at, _)| *at);
    all
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let re = regex_lite::Regex::new(&format!(r#"(?i)\s{name}\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#)).ok()?;
    let c = re.captures(tag)?;
    c.get(1).or(c.get(2)).or(c.get(3)).map(|m| m.as_str().trim().to_string())
}

/// Badges, logos, icons, store and donation buttons: not pictures of the thing itself.
fn unwanted(s: &str) -> bool {
    const WORDS: &[&str] = &[
        "badge", "shields.io", "/workflows/", "/actions/", "travis-ci", "appveyor", "codecov", "coveralls", "circleci", "logo",
        "icon", "avatar", "banner", "ko-fi", "kofi", "patreon", "paypal", "liberapay", "opencollective", "buymeacoffee",
        "buy me a coffee", "sponsor", "donate", "discord", "get it on", "get-it-on", "play.google", "google-play", "f-droid",
        "fdroid", "flathub", "app store", "appstore", "star-history", "contrib.rocks", "repobeats", "api.star", "download",
        "weblate", "crowdin", "transifex", "license", "gitter", "matrix.to", "twitter", "mastodon", "youtube", "reddit",
    ];
    let lower = s.to_ascii_lowercase();
    WORDS.iter().any(|w| lower.contains(w))
}

/// Raster pictures only (SVGs are nearly always badges or logos); addresses without an
/// extension (GitHub attachments) are allowed.
fn is_picture(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    let file = path.rsplit('/').next().unwrap_or("");
    match file.rsplit_once('.') {
        Some((_, ext)) => matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif"),
        None => true,
    }
}

/// An https address for a picture the README names, relative ones read from the repository.
fn resolve(repo: &str, src: &str) -> Option<String> {
    let src = src.trim();
    if src.starts_with("http://") || src.starts_with("data:") || src.starts_with("//") {
        return None;
    }
    if let Some(rest) = src.strip_prefix("https://github.com/") {
        // A file page (`blob`) or its raw form: the picture itself is on raw.githubusercontent.com.
        let parts: Vec<&str> = rest.splitn(4, '/').collect();
        if let [owner, name, "blob" | "raw", path] = parts.as_slice() {
            return Some(format!("https://raw.githubusercontent.com/{owner}/{name}/{path}").replace("?raw=true", ""));
        }
        return Some(src.to_string());
    }
    if src.starts_with("https://") {
        return Some(src.to_string());
    }
    if src.contains("://") || src.contains("..") {
        return None;
    }
    let path = src.trim_start_matches("./").trim_start_matches('/');
    (!path.is_empty()).then(|| format!("https://raw.githubusercontent.com/{repo}/HEAD/{path}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_screenshots_and_drops_badges_and_logos() {
        let text = r#"
<p align="center"><img src="assets/logo.png" width="300"></p>

[![Build](https://github.com/o/r/actions/workflows/ci.yml/badge.svg)](x)
[![Discord](https://img.shields.io/discord/1.svg)](y)
<a href="z"><img src="https://ko-fi.com/img/button.png" alt="Ko-fi"></a>

## Screenshots
![Main window](docs/screenshot-1.png)
<img src="./docs/game.jpg" alt="In game" width="640">
<img src="docs/tiny.png" width="64">
![Second](https://github.com/o/r/blob/main/docs/shot2.webp?raw=true)
![attached](https://github.com/user-attachments/assets/0f3e-11)
![Again](docs/screenshot-1.png)
![insecure](http://example.com/a.png)
![climb](../other/a.png)
"#;
        assert_eq!(
            pictures("o/r", text),
            vec![
                "https://raw.githubusercontent.com/o/r/HEAD/docs/screenshot-1.png",
                "https://raw.githubusercontent.com/o/r/HEAD/docs/game.jpg",
                "https://raw.githubusercontent.com/o/r/main/docs/shot2.webp",
                "https://github.com/user-attachments/assets/0f3e-11",
            ]
        );
    }

    #[test]
    fn only_owner_slash_repo() {
        assert!(valid_repo("PCSX2/pcsx2"));
        assert!(!valid_repo("a/b/c"));
        assert!(!valid_repo("../x"));
        assert!(!valid_repo("a/b?x"));
    }
}
