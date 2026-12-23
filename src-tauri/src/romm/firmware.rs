//! BIOS and firmware files on the server.

use reqwest::{Response, StatusCode};
use serde::Deserialize;

use crate::config::RommAuth;
use crate::text::url_escape;

use super::sign_in::token_scopes;
use super::{api_url, http, short_error};

/// A BIOS, firmware or key file stored on the server for a platform.
#[derive(Debug, Clone, Deserialize)]
pub struct Firmware {
    pub id: i64,
    pub file_name: String,
    #[serde(default)]
    pub file_size_bytes: u64,
    /// Lowercase hex, when RomM has hashed the file.
    #[serde(default)]
    pub sha1_hash: Option<String>,
    #[serde(default)]
    pub missing_from_fs: bool,
}

#[derive(Deserialize)]
struct Platform {
    id: i64,
    slug: String,
    #[serde(default)]
    fs_slug: Option<String>,
}

/// Why firmware could not be read from the server.
#[derive(Debug, PartialEq)]
pub enum FirmwareError {
    /// This sign-in may not read firmware (signed in before Romora asked for it). Signing in
    /// again fixes it.
    NotAllowed,
    Failed(String),
}

/// Whether this sign-in may read firmware. Tokens Romora cannot read are given the benefit
/// of the doubt; the server has the last word.
pub fn can_read_firmware(auth: &RommAuth) -> bool {
    token_scopes(&auth.access_token).is_none_or(|s| s.iter().any(|x| x == "firmware.read"))
}

async fn get_firmware(auth: &RommAuth, path: &str) -> Result<Response, FirmwareError> {
    let r = http()
        .get(api_url(auth, path).map_err(FirmwareError::Failed)?)
        .bearer_auth(&auth.access_token)
        .send()
        .await
        .map_err(|e| FirmwareError::Failed(short_error(&e)))?;
    match r.status() {
        s if s.is_success() => Ok(r),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(FirmwareError::NotAllowed),
        s => Err(FirmwareError::Failed(format!("RomM answered {s} for {path}"))),
    }
}

/// Firmware files the server has for the platform with this slug.
pub async fn list_firmware(auth: &RommAuth, platform_slug: &str) -> Result<Vec<Firmware>, FirmwareError> {
    if !can_read_firmware(auth) {
        return Err(FirmwareError::NotAllowed);
    }
    let failed = |e: reqwest::Error| FirmwareError::Failed(e.to_string());
    let platforms: Vec<Platform> = get_firmware(auth, "/api/platforms").await?.json().await.map_err(failed)?;
    let Some(p) = platforms.iter().find(|p| p.slug == platform_slug || p.fs_slug.as_deref() == Some(platform_slug)) else {
        return Ok(Vec::new());
    };
    let all: Vec<Firmware> = get_firmware(auth, &format!("/api/firmware?platform_id={}", p.id)).await?.json().await.map_err(failed)?;
    Ok(all.into_iter().filter(|f| !f.missing_from_fs).collect())
}

/// Downloads one firmware file. Small (a few MB at most), so it is read into memory.
pub async fn download_firmware(auth: &RommAuth, f: &Firmware) -> Result<Vec<u8>, FirmwareError> {
    let path = format!("/api/firmware/{}/content/{}", f.id, url_escape(&f.file_name));
    let bytes = get_firmware(auth, &path).await?.bytes().await.map_err(|e| FirmwareError::Failed(e.to_string()))?;
    Ok(bytes.to_vec())
}
