//! Minimal RomM API client: sign in, list games, fetch covers, download ROMs and sync saves.
//! Written against RomM 5.x (`/api/token`, `/api/roms`, `/api/roms/{id}/content/{file}`,
//! `/api/saves`), with fallbacks for 4.x where the save endpoints differ.

mod firmware;
mod roms;
mod saves;
mod server;
mod sign_in;
#[cfg(test)]
mod tests;

pub use firmware::{Firmware, FirmwareError, download_firmware, list_firmware};
pub use roms::{Details, Rom, details, list_roms, picture_data_url};
pub use saves::{RemoteSave, download_save, list_saves, upload_save};
pub use server::{ServerInfo, auth_probe, normalize_url, probe};
pub use sign_in::{SIGN_IN_EXPIRED, ensure_fresh, login, revoke_client_token};
pub(crate) use sign_in::login_oauth;

use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::{Client, Response, StatusCode};

use crate::config::RommAuth;

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn http() -> Client {
    crate::http::client()
}

fn http_bounded() -> Client {
    Client::builder()
        .user_agent(concat!("Romora/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .expect("bounded HTTP client builds")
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

pub async fn get(auth: &RommAuth, path_and_query: &str) -> Result<Response, String> {
    get_with_client(&http(), auth, path_and_query).await
}

/// The server's address plus a path, refused when the result would point anywhere else. Paths
/// can come from the server itself (cover and content paths), and one like `@other.host/x`
/// would otherwise send the sign-in token to another host.
pub(crate) fn api_url(auth: &RommAuth, path_and_query: &str) -> Result<reqwest::Url, String> {
    let base = reqwest::Url::parse(&auth.url).map_err(|e| format!("Bad RomM address {}: {e}", auth.url))?;
    let url = reqwest::Url::parse(&format!("{}{}", auth.url, path_and_query))
        .map_err(|e| format!("Bad RomM path {path_and_query}: {e}"))?;
    if !path_and_query.starts_with('/') || url.origin() != base.origin() || !url.username().is_empty() {
        return Err(format!("RomM gave a path outside its own address: {path_and_query}"));
    }
    Ok(url)
}

async fn get_with_client(client: &Client, auth: &RommAuth, path_and_query: &str) -> Result<Response, String> {
    let r = client
        .get(api_url(auth, path_and_query)?)
        .bearer_auth(&auth.access_token)
        .send()
        .await
        .map_err(|e| short_error(&e))?;
    match r.status() {
        s if s.is_success() => Ok(r),
        StatusCode::UNAUTHORIZED => Err(SIGN_IN_EXPIRED.into()),
        s => Err(format!("RomM answered {s} for {path_and_query}")),
    }
}

pub async fn get_bounded(auth: &RommAuth, path_and_query: &str) -> Result<Response, String> {
    get_with_client(&http_bounded(), auth, path_and_query).await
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

async fn json(auth: &RommAuth, path: &str) -> Option<serde_json::Value> {
    get(auth, path).await.ok()?.json().await.ok()
}

/// Unix seconds from RomM's ISO 8601 times (`2026-12-03T20:37:02.123+00:00` or `...Z`).
pub fn parse_time(iso: &str) -> Option<i64> {
    let (date, rest) = iso.trim().split_once(['T', ' '])?;
    let mut d = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let time_end = rest.find(['Z', 'z', '+', '-']).unwrap_or(rest.len());
    let (time, zone) = rest.split_at(time_end);
    let mut t = time.split(':');
    let h: i64 = t.next()?.parse().ok()?;
    let min: i64 = t.next()?.parse().ok()?;
    let sec: i64 = t.next().map(|s| s.split('.').next().unwrap_or("0").parse().ok()).unwrap_or(Some(0))?;
    let offset = match zone.chars().next() {
        Some(sign @ ('+' | '-')) => {
            let z = zone[1..].replace(':', "");
            let (zh, zm) = (z.get(0..2)?.parse::<i64>().ok()?, z.get(2..4).unwrap_or("00").parse::<i64>().ok()?);
            let o = zh * 3600 + zm * 60;
            if sign == '+' { o } else { -o }
        }
        _ => 0,
    };
    // Days since 1970-01-01, from Howard Hinnant's civil calendar algorithm.
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + min * 60 + sec - offset)
}
