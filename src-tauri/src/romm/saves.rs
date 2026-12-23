//! Save files on the server.

use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

use crate::config::RommAuth;

use super::sign_in::{RESIGN_FOR_SAVES, SIGN_IN_EXPIRED};
use super::{get, http, json, short_error};

/// One save file stored on RomM.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteSave {
    pub id: i64,
    pub rom_id: i64,
    pub file_name: String,
    #[serde(default)]
    pub emulator: Option<String>,
    #[serde(default)]
    pub file_size_bytes: u64,
    /// ISO 8601, changes whenever the file is replaced.
    pub updated_at: String,
    /// Older servers serve the file from here instead of `/api/saves/{id}/content`.
    #[serde(default)]
    pub download_path: Option<String>,
    #[serde(default)]
    pub missing_from_fs: bool,
}

/// The account's saves, for one game or all of them.
pub async fn list_saves(auth: &RommAuth, rom_id: Option<i64>) -> Result<Vec<RemoteSave>, String> {
    let path = match rom_id {
        Some(id) => format!("/api/saves?rom_id={id}"),
        None => "/api/saves".to_string(),
    };
    let all: Vec<RemoteSave> = get(auth, &path).await?.json().await.map_err(|e| e.to_string())?;
    // Some servers ignore the filter; never let another game's save through.
    Ok(all
        .into_iter()
        .filter(|s| !s.missing_from_fs && rom_id.is_none_or(|id| s.rom_id == id))
        .collect())
}

/// The bytes of a save on RomM.
pub async fn download_save(auth: &RommAuth, save: &RemoteSave) -> Result<Vec<u8>, String> {
    let current = format!("/api/saves/{}/content", save.id);
    let response = match get(auth, &current).await {
        Ok(r) => r,
        Err(e) => match save.download_path.as_deref().filter(|p| p.starts_with('/')) {
            Some(legacy) => get(auth, legacy).await?,
            None => return Err(e),
        },
    };
    Ok(response.bytes().await.map_err(|e| format!("Save download interrupted: {e}"))?.to_vec())
}

/// Stores `bytes` as `file_name` for a game, replacing the save of that name if there is one.
pub async fn upload_save(
    auth: &RommAuth,
    rom_id: i64,
    emulator: Option<&str>,
    file_name: &str,
    bytes: Vec<u8>,
) -> Result<RemoteSave, String> {
    let mut query: Vec<(&str, String)> = vec![("rom_id", rom_id.to_string()), ("overwrite", "true".into())];
    if let Some(e) = emulator {
        query.push(("emulator", e.to_string()));
    }
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name(file_name.to_string())
        .mime_str("application/octet-stream")
        .map_err(|e| e.to_string())?;
    let form = reqwest::multipart::Form::new().part("saveFile", part);
    let r = http()
        .post(format!("{}/api/saves", auth.url))
        .query(&query)
        .bearer_auth(&auth.access_token)
        .multipart(form)
        .send()
        .await
        .map_err(|e| short_error(&e))?;
    match r.status() {
        s if s.is_success() => r.json().await.map_err(|e| format!("RomM answered the upload oddly: {e}")),
        StatusCode::UNAUTHORIZED => Err(SIGN_IN_EXPIRED.into()),
        StatusCode::FORBIDDEN => Err(RESIGN_FOR_SAVES.into()),
        StatusCode::PAYLOAD_TOO_LARGE => Err(format!("{file_name} is larger than your RomM server accepts")),
        s => Err(format!("RomM refused to store {file_name} ({s})")),
    }
}
