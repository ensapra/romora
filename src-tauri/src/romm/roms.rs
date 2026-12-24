//! The game list, and a game's details and pictures.

use serde::{Deserialize, Serialize};

use crate::config::RommAuth;

use super::{get, get_bounded, json, short_error};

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
    /// SHA-1 of the ROM file, lowercase hex, when RomM has hashed it.
    #[serde(default)]
    pub sha1_hash: Option<String>,
    /// RetroAchievements game id, when RomM matched the game there (RomM 4.0 and later).
    #[serde(default)]
    pub ra_id: Option<i64>,
    /// IGDB game id, when RomM matched the game there.
    #[serde(default)]
    pub igdb_id: Option<i64>,
    /// The signed-in player's own data for this ROM (last played), when RomM sends it.
    #[serde(default)]
    pub rom_user: Option<RomUser>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RomUser {
    #[serde(default)]
    pub last_played: Option<String>,
}

impl Rom {
    /// The RetroAchievements game id RomM matched, if any.
    pub fn ra_id(&self) -> Option<u64> {
        self.ra_id.filter(|&id| id > 0).map(|id| id as u64)
    }

    /// The IGDB game id RomM matched, if any.
    pub fn igdb_id(&self) -> Option<u64> {
        self.igdb_id.filter(|&id| id > 0).map(|id| id as u64)
    }
}

#[derive(Deserialize)]
pub(super) struct Page {
    pub(super) items: Vec<Rom>,
    #[serde(default)]
    pub(super) total: Option<u64>,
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
        let page: Page = get_bounded(auth, &path).await?.json().await.map_err(|e| e.to_string())?;
        let n = page.items.len();
        all.extend(page.items);
        let done = n < LIMIT || page.total.is_some_and(|t| all.len() as u64 >= t);
        if done {
            return Ok(all);
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, serde::Deserialize)]
pub struct Details {
    pub summary: Option<String>,
    /// 0 to 10.
    pub rating: Option<f64>,
    pub genres: Vec<String>,
    pub release_year: Option<i32>,
    /// ISO 8601.
    pub last_played: Option<String>,
    pub minutes_played: Option<u64>,
    /// ISO 8601 time of the newest save on RomM.
    pub latest_save: Option<String>,
    pub latest_save_name: Option<String>,
    /// Pictures of the game being played, best first: https addresses, or paths on the RomM
    /// server (fetched through `game_picture`, since they need the sign-in).
    #[serde(default)]
    pub screenshots: Vec<String>,
}

/// Everything shown on a game's info panel. Each part is best effort: a server or account
/// without play history or saves just leaves those fields empty.
pub async fn details(auth: &RommAuth, rom_id: i64) -> Result<Details, String> {
    let rom_path = format!("/api/roms/{rom_id}");
    let sessions_path = format!("/api/play-sessions?rom_id={rom_id}&limit=1000");
    let saves_path = format!("/api/saves?rom_id={rom_id}");
    let (rom, sessions, saves) = futures_util::join!(
        get(auth, &rom_path),
        json(auth, &sessions_path),
        json(auth, &saves_path)
    );
    let rom: serde_json::Value = rom?.json().await.map_err(|e| e.to_string())?;
    let mut d = Details {
        summary: rom.get("summary").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).map(str::to_string),
        ..Default::default()
    };
    if let Some(m) = rom.get("metadatum") {
        d.rating = m.get("average_rating").and_then(|v| v.as_f64()).map(|r| if r > 10.0 { r / 10.0 } else { r });
        d.genres = m
            .get("genres")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|g| g.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        d.release_year = m
            .get("first_release_date")
            .and_then(|v| v.as_i64())
            // Unix seconds or milliseconds, depending on the provider.
            .map(|t| if t > 100_000_000_000 { t / 1000 } else { t })
            .map(|secs| 1970 + (secs as f64 / 31_556_952.0) as i32);
    }
    d.screenshots = screenshots(&rom);
    d.last_played = rom
        .pointer("/rom_user/last_played")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    if let Some(list) = sessions.as_ref().and_then(|v| v.as_array()) {
        let ms: u64 = list.iter().filter_map(|s| s.get("duration_ms")?.as_u64()).sum();
        d.minutes_played = Some(ms / 60_000);
        if d.last_played.is_none() {
            d.last_played = list
                .iter()
                .filter_map(|s| s.get("end_time")?.as_str())
                .max()
                .map(str::to_string);
        }
    }
    if let Some(list) = saves.as_ref().and_then(|v| v.as_array()) {
        if let Some(newest) = list.iter().max_by_key(|s| s.get("updated_at").and_then(|v| v.as_str()).unwrap_or("")) {
            d.latest_save = newest.get("updated_at").and_then(|v| v.as_str()).map(str::to_string);
            d.latest_save_name = newest.get("file_name").and_then(|v| v.as_str()).map(str::to_string);
        }
    }
    Ok(d)
}

/// The most pictures a game's slideshow shows.
pub const MAX_SCREENSHOTS: usize = 10;

/// A game's screenshots from its RomM entry: the ones RomM keeps itself (`merged_screenshots`,
/// from every metadata provider), else the metadata provider's own addresses.
pub(super) fn screenshots(rom: &serde_json::Value) -> Vec<String> {
    let list = |key: &str, ok: fn(&str) -> bool| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in rom.get(key).and_then(|v| v.as_array()).into_iter().flatten().filter_map(|v| v.as_str()) {
            if ok(s) && !out.iter().any(|x| x == s) {
                out.push(s.to_string());
            }
        }
        out.truncate(MAX_SCREENSHOTS);
        out
    };
    let kept = list("merged_screenshots", |s| s.starts_with('/') && !s.starts_with("//"));
    if !kept.is_empty() {
        return kept;
    }
    list("url_screenshots", |s| s.starts_with("https://"))
}

/// A picture on the RomM server as a `data:` address, so the app can show it whatever the
/// server's address (plain http on a home network included). Only images, and not huge ones.
pub async fn picture_data_url(auth: &RommAuth, path: &str) -> Result<String, String> {
    use base64::Engine;
    const MAX: usize = 8 * 1024 * 1024;
    let r = get_bounded(auth, path).await?;
    let mime = r
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
        .unwrap_or_default();
    if !mime.starts_with("image/") || mime.contains("svg") {
        return Err(format!("RomM sent no picture for {path}"));
    }
    if r.content_length().is_some_and(|n| n as usize > MAX) {
        return Err(format!("The picture at {path} is too big"));
    }
    let bytes = r.bytes().await.map_err(|e| short_error(&e))?;
    if bytes.len() > MAX {
        return Err(format!("The picture at {path} is too big"));
    }
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes)))
}
