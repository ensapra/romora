//! Finding and checking a RomM server.

use reqwest::{Client, StatusCode};
use serde::Serialize;

use crate::config::RommAuth;

use super::sign_in::SIGN_IN_EXPIRED;
use super::{get, http, json, short_error};

/// `https://host/` from whatever the user typed: adds a scheme and drops a trailing `/api`.
pub fn normalize_url(input: &str) -> Result<String, String> {
    let mut s = input.trim().trim_end_matches('/').to_string();
    if s.is_empty() {
        return Err("Enter your RomM address".into());
    }
    if !has_scheme(&s) {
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
    /// The connection is plain http: the UI warns before the password is sent.
    pub insecure: bool,
}

/// Checks that `url` answers like a RomM server.
///
/// Without a scheme only https is used, so a password is never sent unencrypted unless the
/// player typed `http://` themselves. When https fails but plain http answers, the error says
/// so, and the player can choose to type `http://`.
pub async fn probe(input: &str) -> Result<ServerInfo, String> {
    let url = normalize_url(input)?;
    let client = http();
    match heartbeat(&client, &url).await {
        Ok(info) => Ok(info),
        Err(e) if !has_scheme(input) => {
            let plain = url.replacen("https://", "http://", 1);
            if heartbeat(&client, &plain).await.is_ok() {
                Err(format!(
                    "{url} has no secure connection, but {plain} answers. Type the address with http:// \
                     to connect anyway. Your password will then travel unencrypted, so only do this on \
                     a network you trust."
                ))
            } else {
                Err(e)
            }
        }
        Err(e) => Err(e),
    }
}

pub(super) fn has_scheme(input: &str) -> bool {
    let t = input.trim().to_ascii_lowercase();
    t.starts_with("http://") || t.starts_with("https://")
}

/// True when talking to `url` sends everything, passwords included, unencrypted.
pub fn is_insecure(url: &str) -> bool {
    url.trim().to_ascii_lowercase().starts_with("http://")
}

async fn heartbeat(client: &Client, url: &str) -> Result<ServerInfo, String> {
    match client.get(format!("{url}/api/heartbeat")).send().await {
        Ok(r) if r.status().is_success() => {
            let body: serde_json::Value = r.json().await.unwrap_or_default();
            if body.get("SYSTEM").is_none() {
                return Err(format!("{url} answered, but it does not look like RomM"));
            }
            let version = body.pointer("/SYSTEM/VERSION").and_then(|v| v.as_str()).map(str::to_string);
            Ok(ServerInfo { insecure: is_insecure(url), url: url.to_string(), version })
        }
        Ok(r) => Err(format!("{url} answered with {}", r.status())),
        Err(e) => Err(format!("Could not reach {url}: {}", short_error(&e))),
    }
}

/// A bounded authenticated health check for a configured server.
pub async fn auth_probe(auth: &RommAuth) -> Result<(), String> {
    let client = Client::builder()
        .user_agent(concat!("Romora/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client.get(format!("{}/api/roms?limit=1&offset=0", auth.url))
        .bearer_auth(&auth.access_token).send().await.map_err(|e| short_error(&e))?;
    match response.status() {
        s if s.is_success() => Ok(()),
        StatusCode::UNAUTHORIZED => Err(SIGN_IN_EXPIRED.into()),
        s => Err(format!("RomM answered {s} during connection check")),
    }
}
