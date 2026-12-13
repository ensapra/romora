//! Fetching what an Addon declares: only https, only its own hosts (redirects too), with
//! conditional requests (ETag / Last-Modified) when the server supports them and the last good
//! copy kept on disk for offline use.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::manifest::{Format, Manifest, Request};

/// Far above any real catalog page, so a broken server can't fill memory.
pub(crate) const MAX_BYTES: usize = 48 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(45);

/// Kept beside each cached response.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Meta {
    etag: Option<String>,
    modified: Option<String>,
    /// Unix seconds.
    fetched_at: i64,
}

/// A client that only follows redirects to the Addon's own hosts.
pub fn client(addon: &Manifest) -> reqwest::Client {
    let hosts: Vec<String> = addon.hosts.iter().map(|h| h.to_ascii_lowercase()).collect();
    reqwest::Client::builder()
        .user_agent(concat!("Romora/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            let ok = attempt.url().scheme() == "https"
                && attempt.url().host_str().is_some_and(|h| hosts.iter().any(|x| x.eq_ignore_ascii_case(h)));
            if attempt.previous().len() > 5 {
                attempt.error("too many redirects")
            } else if ok {
                attempt.follow()
            } else {
                let msg = format!("redirect to {} is outside the Addon's hosts", attempt.url());
                attempt.error(msg)
            }
        }))
        .build()
        .expect("addon HTTP client builds")
}

/// One fetched request: its value, and whether it came from the copy on disk.
pub struct Fetched {
    pub value: Value,
    pub offline: bool,
    /// Why the network copy could not be used, when `offline`.
    pub error: Option<String>,
}

fn files(cache: &Path, id: &str) -> (PathBuf, PathBuf) {
    (cache.join(format!("{id}.json")), cache.join(format!("{id}.meta.json")))
}

/// Fetches a catalog request: all its pages, the first answering mirror. Falls back to the
/// last good copy on disk when the network fails.
pub async fn request(http: &reqwest::Client, addon: &Manifest, req: &Request, cache: &Path) -> Result<Fetched, String> {
    let (body_file, meta_file) = files(cache, &req.id);
    let meta: Meta = read_json(&meta_file).unwrap_or_default();
    let have = body_file.is_file();
    let mut last_error = String::from("no address answered");
    for url in &req.urls {
        match fetch_all(http, addon, req, url, if have { Some(&meta) } else { None }).await {
            Ok(Answer::NotModified) => {
                if let Some(value) = read_json::<Value>(&body_file) {
                    write_json(&meta_file, &Meta { fetched_at: super::now(), ..meta });
                    return Ok(Fetched { value, offline: false, error: None });
                }
            }
            Ok(Answer::New { value, etag, modified }) => {
                std::fs::create_dir_all(cache).ok();
                write_json(&body_file, &value);
                write_json(&meta_file, &Meta { etag, modified, fetched_at: super::now() });
                return Ok(Fetched { value, offline: false, error: None });
            }
            Err(e) => last_error = e,
        }
    }
    match read_json::<Value>(&body_file) {
        Some(value) => Ok(Fetched { value, offline: true, error: Some(last_error) }),
        None => Err(last_error),
    }
}

enum Answer {
    NotModified,
    New { value: Value, etag: Option<String>, modified: Option<String> },
}

async fn fetch_all(http: &reqwest::Client, addon: &Manifest, req: &Request, url: &str, meta: Option<&Meta>) -> Result<Answer, String> {
    let Some(pages) = &req.pages else {
        return fetch_one(http, addon, url, req.format, meta).await;
    };
    let mut items = Vec::new();
    let mut cursor: Option<String> = None;
    let mut first = None;
    for page in 0..pages.max {
        let mut u = addon.allowed(url)?;
        if let Some(c) = &cursor {
            u.query_pairs_mut().append_pair(&pages.param, c);
        }
        // Only the first page is asked conditionally: an unchanged first page of a cursor API
        // says nothing about the rest, so later pages are always fetched.
        let answer = fetch_one(http, addon, u.as_str(), Format::Json, if page == 0 { meta } else { None }).await?;
        let Answer::New { value, etag, modified } = answer else {
            return Ok(Answer::NotModified);
        };
        if page == 0 {
            first = Some((etag, modified));
        }
        match value.get(&pages.items) {
            Some(Value::Array(a)) => items.extend(a.iter().cloned()),
            _ => return Err(format!("{url}: the answer has no `{}` list", pages.items)),
        }
        cursor = value.get(&pages.next).and_then(Value::as_str).filter(|c| !c.is_empty()).map(String::from);
        if cursor.is_none() {
            break;
        }
    }
    let (etag, modified) = first.unwrap_or_default();
    Ok(Answer::New { value: Value::Array(items), etag, modified })
}

async fn fetch_one(http: &reqwest::Client, addon: &Manifest, url: &str, format: Format, meta: Option<&Meta>) -> Result<Answer, String> {
    let u = addon.allowed(url)?;
    let mut rb = http.get(u.clone());
    if let Some(m) = meta {
        if let Some(e) = &m.etag {
            rb = rb.header(reqwest::header::IF_NONE_MATCH, e);
        }
        if let Some(lm) = &m.modified {
            rb = rb.header(reqwest::header::IF_MODIFIED_SINCE, lm);
        }
    }
    let r = rb.send().await.map_err(|e| format!("{}: {e}", u.host_str().unwrap_or_default()))?;
    if r.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(Answer::NotModified);
    }
    if !r.status().is_success() {
        return Err(format!("{u} answered {}", r.status()));
    }
    let header = |n: reqwest::header::HeaderName| r.headers().get(n).and_then(|v| v.to_str().ok()).map(String::from);
    let (etag, modified) = (header(reqwest::header::ETAG), header(reqwest::header::LAST_MODIFIED));
    if r.content_length().is_some_and(|n| n as usize > MAX_BYTES) {
        return Err(format!("{u} is larger than {} MB", MAX_BYTES / 1024 / 1024));
    }
    let bytes = r.bytes().await.map_err(|e| format!("{u}: {e}"))?;
    if bytes.len() > MAX_BYTES {
        return Err(format!("{u} is larger than {} MB", MAX_BYTES / 1024 / 1024));
    }
    let value = decode(&bytes, format).map_err(|e| format!("{u}: {e}"))?;
    Ok(Answer::New { value, etag, modified })
}

/// A response body as JSON: the document itself, or for a zip, every `.json` file in it by path.
pub fn decode(bytes: &[u8], format: Format) -> Result<Value, String> {
    match format {
        Format::Json => serde_json::from_slice(bytes).map_err(|e| format!("not JSON: {e}")),
        Format::Zip => {
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("not a zip: {e}"))?;
            let mut out = serde_json::Map::new();
            let mut total = 0usize;
            for i in 0..zip.len() {
                let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
                let Some(name) = f.enclosed_name().map(|p| p.to_string_lossy().replace('\\', "/")) else { continue };
                if !f.is_file() || !name.to_ascii_lowercase().ends_with(".json") {
                    continue;
                }
                total += f.size() as usize;
                if total > MAX_BYTES {
                    return Err("unpacks to more than the limit".into());
                }
                let mut text = Vec::with_capacity(f.size() as usize);
                (&mut f).take(MAX_BYTES as u64).read_to_end(&mut text).map_err(|e| e.to_string())?;
                match serde_json::from_slice(&text) {
                    Ok(v) => {
                        out.insert(name, v);
                    }
                    Err(e) => log::warn!("Skipping {name} in a catalog zip: {e}"),
                }
            }
            Ok(Value::Object(out))
        }
        Format::Xml => xml(&String::from_utf8_lossy(bytes)),
        Format::Text => Ok(Value::String(String::from_utf8_lossy(bytes).into_owned())),
    }
}

/// An XML document as nested `{ "tag", "attrs", "text", "children" }` maps, so scripts can read
/// it like JSON. Comments, declarations and processing instructions are left out.
fn xml(text: &str) -> Result<Value, String> {
    use quick_xml::events::{BytesStart, Event};
    fn element(e: &BytesStart) -> Result<serde_json::Map<String, Value>, String> {
        let mut attrs = serde_json::Map::new();
        for a in e.attributes() {
            let a = a.map_err(|e| format!("not XML: {e}"))?;
            let key = a.key.as_ref().to_string();
            let value = a.unescape_value().map_err(|e| format!("not XML: {e}"))?.into_owned();
            attrs.insert(key, Value::String(value));
        }
        let mut m = serde_json::Map::new();
        m.insert("tag".into(), Value::String(e.name().as_ref().to_string()));
        m.insert("attrs".into(), Value::Object(attrs));
        m.insert("text".into(), Value::String(String::new()));
        m.insert("children".into(), Value::Array(Vec::new()));
        Ok(m)
    }
    fn close(stack: &mut Vec<serde_json::Map<String, Value>>, done: serde_json::Map<String, Value>) -> Option<Value> {
        match stack.last_mut() {
            Some(parent) => {
                if let Some(Value::Array(c)) = parent.get_mut("children") {
                    c.push(Value::Object(done));
                }
                None
            }
            None => Some(Value::Object(done)),
        }
    }
    fn push_text(stack: &mut [serde_json::Map<String, Value>], s: &str) {
        if let Some(Value::String(text)) = stack.last_mut().and_then(|m| m.get_mut("text")) {
            text.push_str(s);
        }
    }
    let mut reader = quick_xml::Reader::from_str(text);
    let mut stack: Vec<serde_json::Map<String, Value>> = Vec::new();
    loop {
        match reader.read_event().map_err(|e| format!("not XML: {e}"))? {
            Event::Start(e) => {
                if stack.len() >= 64 {
                    return Err("XML nested too deeply".into());
                }
                stack.push(element(&e)?);
            }
            Event::Empty(e) => {
                let done = element(&e)?;
                if let Some(root) = close(&mut stack, done) {
                    return Ok(root);
                }
            }
            Event::End(_) => {
                let done = stack.pop().ok_or("not XML: an end tag without a start")?;
                if let Some(root) = close(&mut stack, done) {
                    return Ok(root);
                }
            }
            Event::Text(t) => push_text(&mut stack, &t.into_inner()),
            Event::CData(t) => push_text(&mut stack, &t.into_inner()),
            Event::GeneralRef(r) => {
                let name = r.into_inner();
                let s = quick_xml::escape::unescape(&format!("&{name};")).map_err(|e| format!("not XML: {e}"))?.into_owned();
                push_text(&mut stack, &s);
            }
            Event::Eof => return Err("not XML: no root element".into()),
            _ => {}
        }
    }
}

/// Fetches one JSON document an Addon names (releases, a profile), without caching.
pub async fn json(http: &reqwest::Client, addon: &Manifest, url: &str) -> Result<Option<Value>, String> {
    let u = addon.allowed(url)?;
    let r = http.get(u.clone()).send().await.map_err(|e| format!("{}: {e}", u.host_str().unwrap_or_default()))?;
    if r.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !r.status().is_success() {
        return Err(format!("{u} answered {}", r.status()));
    }
    let bytes = r.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > MAX_BYTES {
        return Err(format!("{u} is too large"));
    }
    serde_json::from_slice(&bytes).map(Some).map_err(|e| format!("{u}: not JSON: {e}"))
}

pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Written next to the file and renamed into place, so a crash never leaves half a file.
pub fn write_json<T: Serialize>(path: &Path, v: &T) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, serde_json::to_vec(v).unwrap_or_default()).is_ok() {
        std::fs::rename(&tmp, path).ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_json_files_out_of_a_zip() {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            w.start_file("index.json", o).unwrap();
            std::io::Write::write_all(&mut w, br#"{"a":1}"#).unwrap();
            w.start_file("titles/psx/x.json", o).unwrap();
            std::io::Write::write_all(&mut w, br#"{"id":"x"}"#).unwrap();
            w.start_file("README.md", o).unwrap();
            std::io::Write::write_all(&mut w, b"hi").unwrap();
            w.finish().unwrap();
        }
        let v = decode(buf.get_ref(), Format::Zip).unwrap();
        assert_eq!(v["index.json"]["a"], 1);
        assert_eq!(v["titles/psx/x.json"]["id"], "x");
        assert!(v.get("README.md").is_none());
    }

    #[test]
    fn xml_and_text_answers() {
        let v = decode(br#"<?xml version="1.0"?><!-- c --><list><emulator name="A&amp;B"><entry>x/.Y</entry><entry/></emulator></list>"#, Format::Xml).unwrap();
        assert_eq!(v["tag"], "list");
        let emu = &v["children"][0];
        assert_eq!(emu["attrs"]["name"], "A&B");
        assert_eq!(emu["children"][0]["text"], "x/.Y");
        assert_eq!(emu["children"].as_array().unwrap().len(), 2);
        assert!(decode(b"<a><b></a>", Format::Xml).is_err());
        assert_eq!(decode(b"line 1\nline 2", Format::Text).unwrap(), Value::String("line 1\nline 2".into()));
    }
}
