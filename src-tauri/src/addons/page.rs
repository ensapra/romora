//! Releases read off a project's own download page, the way Obtainium reads one: the page's
//! links (or every address in it, for JSON listings) filtered by a pattern, the newest by
//! sorting, the version from a pattern. Only https, and every page goes through the same
//! client as forge releases.

use std::cmp::Ordering;

use crate::catalog::Page;

use super::releases::{channel_of, Asset, Release};

const MAX_BYTES: usize = 8 * 1024 * 1024;

/// The newest build on the page, as a release with that one file.
pub async fn releases(page: &Page) -> Result<Vec<Release>, String> {
    let mut url = page.url.clone();
    let mut text = get(&url, page).await?;
    for (i, step) in page.follow.iter().enumerate() {
        let next = pick(&links(&text, &url, page.anywhere), step, page).ok_or_else(|| format!("{url}: no link matches step {} of the page's path", i + 1))?;
        text = get(&next, page).await?;
        url = next;
    }
    Ok(release_from(page, &text, &url).into_iter().collect())
}

/// The release the page `text` (at `url`) offers, if a download matches.
pub fn release_from(page: &Page, text: &str, url: &str) -> Option<Release> {
    let filter = if page.links.is_empty() { r"(?i)\.apk($|\?)" } else { page.links.as_str() };
    let link = pick(&links(text, url, page.anywhere), filter, page)?;
    let name = file_name(&link);
    let version = page
        .version
        .as_deref()
        .and_then(|re| version_of(re, page.version_groups.as_deref().unwrap_or("$1"), if page.version_from_page { text } else { &link }))
        .unwrap_or_else(|| name.clone());
    Some(Release {
        channel: channel_of(&version, "", false),
        published: None,
        assets: vec![Asset { name, url: link, size: 0, sha256: None, platform: None }],
        version,
        repo: None,
    })
}

async fn get(url: &str, page: &Page) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err(format!("{url} is not an https address"));
    }
    let mut rb = crate::http::client().get(url);
    if let Some(ua) = page.user_agent.as_deref().filter(|ua| ua.len() <= 200 && !ua.contains(['\r', '\n'])) {
        rb = rb.header(reqwest::header::USER_AGENT, ua);
    }
    let r = rb.send().await.map_err(|e| format!("Could not reach {url}: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("{url} answered {}", r.status()));
    }
    let bytes = r.bytes().await.map_err(|e| format!("{url}: {e}"))?;
    if bytes.len() > MAX_BYTES {
        return Err(format!("{url} is too large"));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Every https address the page links to (or names anywhere, with `anywhere`), absolute and
/// unescaped, in page order without repeats.
pub fn links(text: &str, base: &str, anywhere: bool) -> Vec<String> {
    let base = reqwest::Url::parse(base).ok();
    let href = regex_lite::Regex::new(r#"(?i)href\s*=\s*["']([^"']+)["']"#).expect("valid");
    let bare = regex_lite::Regex::new(r#"https?:(?:\\?/){2}[^\s"'<>]+"#).expect("valid");
    let found: Vec<String> = if anywhere {
        bare.find_iter(text).map(|m| m.as_str().to_string()).chain(href.captures_iter(text).map(|c| c[1].to_string())).collect()
    } else {
        href.captures_iter(text).map(|c| c[1].to_string()).collect()
    };
    let mut out: Vec<String> = Vec::new();
    for raw in found {
        let raw = raw.replace("\\/", "/").replace("&amp;", "&");
        let abs = match &base {
            Some(b) => b.join(&raw).map(|u| u.to_string()).unwrap_or(raw),
            None => raw,
        };
        if abs.starts_with("https://") && !out.contains(&abs) {
            out.push(abs);
        }
    }
    out
}

/// The link `filter` picks: the highest after sorting, or the first on the page.
fn pick(links: &[String], filter: &str, page: &Page) -> Option<String> {
    let re = regex_lite::Regex::new(filter).ok()?;
    let mut hits: Vec<&String> = links.iter().filter(|l| re.is_match(l)).collect();
    if page.no_sort {
        return hits.first().map(|s| s.to_string());
    }
    let key = |l: &str| if page.by_file { file_name(l) } else { l.to_string() };
    hits.sort_by(|a, b| natural(&key(a), &key(b)));
    if page.reverse { hits.first() } else { hits.last() }.map(|s| s.to_string())
}

fn file_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    path.trim_end_matches('/').rsplit('/').next().unwrap_or(path).to_string()
}

/// Compares text with numbers by value, so `1.10` sorts after `1.9`.
fn natural(a: &str, b: &str) -> Ordering {
    let chunks = |s: &str| -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.chars() {
            let digit = c.is_ascii_digit();
            match out.last_mut() {
                Some((d, run)) if *d == digit => run.push(c),
                _ => out.push((digit, c.to_string())),
            }
        }
        out
    };
    let (x, y) = (chunks(a), chunks(b));
    for ((dx, sx), (dy, sy)) in x.iter().zip(&y) {
        let o = match (dx, dy) {
            (true, true) => {
                let (tx, ty) = (sx.trim_start_matches('0'), sy.trim_start_matches('0'));
                tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty))
            }
            _ => sx.cmp(sy),
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    x.len().cmp(&y.len())
}

/// The version `re` finds in `text`, put together as `groups` says (`$1`, or e.g. `$1.$2`).
fn version_of(re: &str, groups: &str, text: &str) -> Option<String> {
    let caps = regex_lite::Regex::new(re).ok()?.captures(text)?;
    let mut out = String::new();
    let mut chars = groups.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' && chars.peek().is_some_and(char::is_ascii_digit) {
            let mut n = String::new();
            while let Some(d) = chars.peek().filter(|d| d.is_ascii_digit()) {
                n.push(*d);
                chars.next();
            }
            out.push_str(n.parse::<usize>().ok().and_then(|i| caps.get(i)).map(|m| m.as_str()).unwrap_or(""));
        } else {
            out.push(c);
        }
    }
    let out = out.trim().to_string();
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(json: serde_json::Value) -> Page {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn picks_the_newest_link_and_its_version() {
        let html = r#"<a href="/files/1_9_4/ppsspp.apk">old</a> <a href="https://www.ppsspp.org/files/1_19_3/ppsspp.apk">new</a> <a href="/files/1_19_3/PPSSPPSetup.exe">pc</a>"#;
        let p = page(serde_json::json!({
            "url": "https://www.ppsspp.org/download/",
            "links": r"\/[0-9]+(?:_[0-9]+){1,2}\/ppsspp\.apk$",
            "version": r"\/(?:(?:([0-9]+)_([0-9]+)\/ppsspp\.)|(?:([0-9]+)_([0-9]+)_([0-9]+)\/ppsspp(\.)))apk$",
            "version_groups": "$1$3.$2$4$6$5"
        }));
        let r = release_from(&p, html, &p.url).unwrap();
        assert_eq!(r.assets[0].url, "https://www.ppsspp.org/files/1_19_3/ppsspp.apk");
        assert_eq!(r.version, "1.19.3");
        assert_eq!(r.assets[0].name, "ppsspp.apk");
    }

    #[test]
    fn reads_addresses_anywhere_in_a_json_listing() {
        let json = r#"{"tag_name":"v0.0.4","assets":[{"browser_download_url":"https:\/\/dl.example.dev\/Eden-Android-v0.0.4-standard.apk"},{"browser_download_url":"https://dl.example.dev/Eden-Android-v0.0.4-legacy.apk"}]}"#;
        let p = page(serde_json::json!({
            "url": "https://stable.example.dev/latest/release.json",
            "links": r"Eden-Android-.*-standard\.apk$",
            "anywhere": true,
            "version": r#""tag_name"\s*:\s*"(?:v)?([^"]+)""#,
            "version_from_page": true
        }));
        let r = release_from(&p, json, &p.url).unwrap();
        assert_eq!(r.assets[0].url, "https://dl.example.dev/Eden-Android-v0.0.4-standard.apk");
        assert_eq!(r.version, "0.0.4");
    }

    #[test]
    fn without_a_pattern_takes_an_apk_and_names_the_version_by_file() {
        let p = page(serde_json::json!({ "url": "https://example.org/dl/" }));
        let r = release_from(&p, r#"<a href='app-2.apk'>x</a><a href="notes.txt">n</a>"#, &p.url).unwrap();
        assert_eq!(r.assets[0].url, "https://example.org/dl/app-2.apk");
        assert_eq!(r.version, "app-2.apk");
        assert!(release_from(&p, "<p>nothing</p>", &p.url).is_none());
    }

    #[test]
    fn numbers_sort_by_value() {
        assert_eq!(natural("v1.10", "v1.9"), Ordering::Greater);
        assert_eq!(natural("a2", "a10"), Ordering::Less);
    }
}
