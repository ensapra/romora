//! Minimal RomM API client: sign in, list games, fetch covers and download ROMs.
//! Written against RomM 5.x (`/api/token`, `/api/roms`, `/api/roms/{id}/content/{file}`).

use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::{Client, Response, StatusCode};
use serde::{Deserialize, Serialize};

use crate::config::RommAuth;

/// Read-only access: enough to browse and download. Save sync will ask for more later.
const SCOPES: &str = "me.read roms.read platforms.read assets.read";

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn http() -> Client {
    Client::builder()
        .user_agent(concat!("Romora/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("HTTP client builds")
}

/// `https://host/` from whatever the user typed: adds a scheme and drops a trailing `/api`.
pub fn normalize_url(input: &str) -> Result<String, String> {
    let mut s = input.trim().trim_end_matches('/').to_string();
    if s.is_empty() {
        return Err("Enter your RomM address".into());
    }
    if !s.starts_with("http://") && !s.starts_with("https://") {
        s = format!("https://{s}");
    }
    if let Some(stripped) = s.strip_suffix("/api") {
        s = stripped.to_string();
    }
    let url = reqwest::Url::parse(&s).map_err(|_| format!("`{input}` is not a valid address"))?;
    if url.host_str().is_none() {
        return Err(format!("`{input}` is not a valid address"));
    }
    Ok(s)
}

#[derive(Debug, Serialize)]
pub struct ServerInfo {
    pub url: String,
    pub version: Option<String>,
}

/// Checks that `url` answers like a RomM server. Tries https first, then http, when no scheme was typed.
pub async fn probe(input: &str) -> Result<ServerInfo, String> {
    let primary = normalize_url(input)?;
    let mut candidates = vec![primary.clone()];
    if !input.trim().starts_with("http") {
        candidates.push(primary.replacen("https://", "http://", 1));
    }
    let client = http();
    let mut last_err = String::new();
    for url in candidates {
        match client.get(format!("{url}/api/heartbeat")).send().await {
            Ok(r) if r.status().is_success() => {
                let body: serde_json::Value = r.json().await.unwrap_or_default();
                let version = body
                    .pointer("/SYSTEM/VERSION")
                    .and_then(|v| v.as_str())
                    .map(str::to_string);
                if body.get("SYSTEM").is_none() {
                    last_err = format!("{url} answered, but it does not look like RomM");
                    continue;
                }
                return Ok(ServerInfo { url, version });
            }
            Ok(r) => last_err = format!("{url} answered with {}", r.status()),
            Err(e) => last_err = format!("Could not reach {url}: {}", short_error(&e)),
        }
    }
    Err(last_err)
}

fn short_error(e: &reqwest::Error) -> String {
    if e.is_timeout() {
        "timed out".into()
    } else if e.is_connect() {
        "connection refused or host not found".into()
    } else {
        e.to_string()
    }
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    expires: i64,
}

async fn token_request(url: &str, form: &[(&str, &str)]) -> Result<TokenResponse, String> {
    let r = http()
        .post(format!("{url}/api/token"))
        .form(form)
        .send()
        .await
        .map_err(|e| short_error(&e))?;
    match r.status() {
        s if s.is_success() => r.json().await.map_err(|e| e.to_string()),
        StatusCode::UNAUTHORIZED => Err("Wrong username or password".into()),
        StatusCode::FORBIDDEN => Err("This account is disabled or lacks permission to browse games".into()),
        s => Err(format!("RomM refused the sign-in ({s})")),
    }
}

pub async fn login(url: &str, username: &str, password: &str) -> Result<RommAuth, String> {
    let t = token_request(
        url,
        &[
            ("grant_type", "password"),
            ("username", username),
            ("password", password),
            ("scope", SCOPES),
        ],
    )
    .await?;
    Ok(RommAuth {
        url: url.to_string(),
        username: username.to_string(),
        access_token: t.access_token,
        refresh_token: t.refresh_token,
        access_expires_at: now() + t.expires,
    })
}

/// Refreshes the access token when it expires within a minute. Returns true when `auth` changed.
pub async fn ensure_fresh(auth: &mut RommAuth) -> Result<bool, String> {
    if auth.access_expires_at - now() > 60 {
        return Ok(false);
    }
    let t = token_request(
        &auth.url,
        &[("grant_type", "refresh_token"), ("refresh_token", &auth.refresh_token)],
    )
    .await
    .map_err(|_| "Your RomM sign-in expired. Sign in again.".to_string())?;
    auth.access_token = t.access_token;
    auth.refresh_token = t.refresh_token;
    auth.access_expires_at = now() + t.expires;
    Ok(true)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rom {
    pub id: i64,
    #[serde(default)]
    pub name: Option<String>,
    pub fs_name: String,
    pub platform_slug: String,
    #[serde(default)]
    pub platform_display_name: Option<String>,
    #[serde(default)]
    pub fs_size_bytes: u64,
    #[serde(default)]
    pub path_cover_small: Option<String>,
    #[serde(default)]
    pub path_cover_large: Option<String>,
    #[serde(default)]
    pub has_multiple_files: bool,
}

#[derive(Deserialize)]
struct Page {
    items: Vec<Rom>,
    #[serde(default)]
    total: Option<u64>,
}

pub async fn get(auth: &RommAuth, path_and_query: &str) -> Result<Response, String> {
    let r = http()
        .get(format!("{}{}", auth.url, path_and_query))
        .bearer_auth(&auth.access_token)
        .send()
        .await
        .map_err(|e| short_error(&e))?;
    match r.status() {
        s if s.is_success() => Ok(r),
        StatusCode::UNAUTHORIZED => Err("Your RomM sign-in expired. Sign in again.".into()),
        s => Err(format!("RomM answered {s} for {path_and_query}")),
    }
}

/// Every game the account can see, all platforms.
pub async fn list_roms(auth: &RommAuth) -> Result<Vec<Rom>, String> {
    const LIMIT: usize = 500;
    let mut all = Vec::new();
    loop {
        let path = format!(
            "/api/roms?limit={LIMIT}&offset={}&order_by=name&order_dir=asc&with_char_index=false",
            all.len()
        );
        let page: Page = get(auth, &path).await?.json().await.map_err(|e| e.to_string())?;
        let n = page.items.len();
        all.extend(page.items);
        let done = n < LIMIT || page.total.is_some_and(|t| all.len() as u64 >= t);
        if done {
            return Ok(all);
        }
    }
}

/// Path of the download endpoint for a ROM. Multi-file games come back as one zip.
pub fn content_path(rom: &Rom) -> String {
    let name: String = url_escape(&rom.fs_name);
    format!("/api/roms/{}/content/{}", rom.id, name)
}

fn url_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_urls() {
        assert_eq!(normalize_url("romm.local:8080/").unwrap(), "https://romm.local:8080");
        assert_eq!(normalize_url("http://10.0.0.2/api").unwrap(), "http://10.0.0.2");
        assert!(normalize_url("  ").is_err());
    }

    #[test]
    fn escapes_file_names() {
        let rom = Rom {
            id: 7,
            name: None,
            fs_name: "Zelda (USA) [!].z64".into(),
            platform_slug: "n64".into(),
            platform_display_name: None,
            fs_size_bytes: 0,
            path_cover_small: None,
            path_cover_large: None,
            has_multiple_files: false,
        };
        assert_eq!(content_path(&rom), "/api/roms/7/content/Zelda%20%28USA%29%20%5B%21%5D.z64");
    }

    #[test]
    fn parses_rom_page() {
        let json = r#"{"items":[{"id":1,"name":"Doom","fs_name":"doom.zip","platform_slug":"dos",
            "fs_size_bytes":123,"path_cover_small":"/assets/romm/resources/roms/1/1/cover/small.png",
            "extra_field":true}],"total":1,"limit":500,"offset":0}"#;
        let page: Page = serde_json::from_str(json).unwrap();
        assert_eq!(page.items[0].name.as_deref(), Some("Doom"));
        assert_eq!(page.total, Some(1));
    }
}
