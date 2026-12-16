//! Minimal RomM API client: sign in, list games, fetch covers, download ROMs and sync saves.
//! Written against RomM 5.x (`/api/token`, `/api/roms`, `/api/roms/{id}/content/{file}`,
//! `/api/saves`), with fallbacks for 4.x where the save endpoints differ.

use std::time::{SystemTime, UNIX_EPOCH};

use reqwest::{Client, Response, StatusCode};
use serde::{Deserialize, Serialize};

use crate::config::RommAuth;

/// Browse, download, and read and write the player's own saves (`assets.write`).
const SCOPES: &str = "me.read roms.read platforms.read assets.read assets.write";
/// Adds play history. Not every account has these, so sign-in falls back to `SCOPES`.
/// Also reads firmware, so emulators that need a BIOS can get it from the server.
const SCOPES_WITH_HISTORY: &str =
    "me.read roms.read platforms.read assets.read assets.write roms.user.read devices.read firmware.read";
/// Adds `me.write`, which RomM asks for before it creates a client token, and
/// `devices.write`, so the same one sign-in can register this device for RomM's per-device
/// save versions (RomM 5.5 and later) without asking the player again.
const SCOPES_WITH_TOKEN: &str =
    "me.read me.write roms.read platforms.read assets.read assets.write roms.user.read devices.read devices.write firmware.read";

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

fn has_scheme(input: &str) -> bool {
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

/// Why RomM gave no token. Callers decide on the kind, never on the wording.
#[derive(Debug, PartialEq)]
enum TokenError {
    WrongPassword,
    /// Anything else: unreachable, forbidden, a scope the server doesn't know.
    Other(String),
}

impl From<TokenError> for String {
    fn from(e: TokenError) -> Self {
        match e {
            TokenError::WrongPassword => "Wrong username or password".into(),
            TokenError::Other(msg) => msg,
        }
    }
}

async fn token_request(url: &str, form: &[(&str, &str)]) -> Result<TokenResponse, TokenError> {
    let r = http()
        .post(format!("{url}/api/token"))
        .form(form)
        .send()
        .await
        .map_err(|e| TokenError::Other(short_error(&e)))?;
    match r.status() {
        s if s.is_success() => r.json().await.map_err(|e| TokenError::Other(e.to_string())),
        StatusCode::UNAUTHORIZED => Err(TokenError::WrongPassword),
        StatusCode::FORBIDDEN => Err(TokenError::Other("This account is disabled or lacks permission to browse games".into())),
        s => Err(TokenError::Other(format!("RomM refused the sign-in ({s})"))),
    }
}

pub async fn login(url: &str, username: &str, password: &str) -> Result<RommAuth, String> {
    let mut auth = login_oauth(url, username, password).await?;
    // A client token never expires and survives server restarts, unlike RomM's refresh
    // tokens (single use, gone after 7 days unused). Servers without client tokens keep
    // the refreshable sign-in.
    if let Ok(client) = create_client_token(&auth).await {
        auth.sign_in_token = Some(std::mem::take(&mut auth.access_token));
        auth.access_token = client.raw_token;
        auth.refresh_token = String::new();
        auth.access_expires_at = i64::MAX;
        auth.client_token_id = Some(client.id);
    }
    Ok(auth)
}

/// A refreshable OAuth sign-in (access + refresh token), without a client token.
pub(crate) async fn login_oauth(url: &str, username: &str, password: &str) -> Result<RommAuth, String> {
    let form = |scope: &'static str| [("grant_type", "password"), ("username", username), ("password", password), ("scope", scope)];
    // Most scopes first. `me.write` lets Romora create its own client token (below); older
    // servers or accounts without play history get fewer scopes rather than no sign-in.
    let mut last = None;
    let mut token = None;
    for scopes in [SCOPES_WITH_TOKEN, SCOPES_WITH_HISTORY, SCOPES] {
        match token_request(url, &form(scopes)).await {
            Ok(t) => {
                token = Some(t);
                break;
            }
            // A wrong password stays wrong.
            Err(TokenError::WrongPassword) => return Err(TokenError::WrongPassword.into()),
            Err(e) => last = Some(e),
        }
    }
    let t = match token {
        Some(t) => t,
        None => return Err(last.map(String::from).unwrap_or_else(|| "RomM refused the sign-in".into())),
    };
    Ok(RommAuth {
        url: url.to_string(),
        username: username.to_string(),
        access_token: t.access_token,
        refresh_token: t.refresh_token,
        access_expires_at: now() + t.expires,
        client_token_id: None,
        sign_in_token: None,
    })
}

#[derive(Deserialize)]
struct ClientToken {
    id: i64,
    raw_token: String,
}

/// What the client token is called in the player's RomM profile, where they can revoke it.
fn client_token_name() -> String {
    let os = match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        "android" => "Android",
        "ios" => "iOS",
        other => other,
    };
    format!("Romora ({os})")
}

/// The scopes a client token gets: what the sign-in holds, minus `me.write`, which was only
/// needed to create it. None when the sign-in cannot create one.
fn client_token_scopes(access_token: &str) -> Option<Vec<String>> {
    let scopes = token_scopes(access_token)?;
    if !scopes.iter().any(|s| s == "me.write") {
        return None;
    }
    Some(scopes.into_iter().filter(|s| s != "me.write").collect())
}

/// Creates a never-expiring RomM client token (`/api/client-tokens`, newer RomM) with the scopes of `auth`.
async fn create_client_token(auth: &RommAuth) -> Result<ClientToken, String> {
    let scopes = client_token_scopes(&auth.access_token).ok_or("this sign-in cannot create client tokens")?;
    let body = serde_json::json!({ "name": client_token_name(), "scopes": scopes, "expires_in": "never" });
    let r = http_bounded()
        .post(api_url(auth, "/api/client-tokens")?)
        .bearer_auth(&auth.access_token)
        .json(&body)
        .send()
        .await
        .map_err(|e| short_error(&e))?;
    if !r.status().is_success() {
        return Err(format!("RomM answered {} when creating a client token", r.status()));
    }
    let token: ClientToken = r.json().await.map_err(|e| e.to_string())?;
    if !token.raw_token.starts_with("rmm_") {
        return Err("RomM sent a client token Romora does not recognise".into());
    }
    Ok(token)
}

/// Revokes client token `id`, signed in with `with`: a newer sign-in's own access token, or
/// the client token itself (newer RomM lets a client token revoke itself). Best effort: a
/// token already revoked in RomM is fine.
pub async fn revoke_client_token(url: String, with: String, id: i64) {
    let auth = RommAuth {
        url,
        username: String::new(),
        access_token: with,
        refresh_token: String::new(),
        access_expires_at: i64::MAX,
        client_token_id: Some(id),
        sign_in_token: None,
    };
    let Ok(target) = api_url(&auth, &format!("/api/client-tokens/{id}")) else { return };
    let _ = http_bounded().delete(target).bearer_auth(&auth.access_token).send().await;
}

/// Refreshes the access token when it expires within a minute. Returns true when `auth` changed.
/// What a sync says when RomM no longer accepts Romora's sign-in.
pub const SIGN_IN_EXPIRED: &str = "Your RomM sign-in expired. Sign in again.";

/// Client tokens never expire. RomM refresh tokens work once, so callers must not refresh the
/// same sign-in twice at the same time (see `Library::romm_auth`).
pub async fn ensure_fresh(auth: &mut RommAuth) -> Result<bool, String> {
    if auth.is_client_token() || auth.access_expires_at - now() > 60 {
        return Ok(false);
    }
    let t = token_request(
        &auth.url,
        &[("grant_type", "refresh_token"), ("refresh_token", &auth.refresh_token)],
    )
    .await
    .map_err(|e| match e {
        TokenError::WrongPassword => SIGN_IN_EXPIRED.to_string(),
        // Offline, a proxy hiccup or a server error: the sign-in itself may be fine.
        TokenError::Other(msg) => format!("Could not reach RomM to renew the sign-in: {msg}"),
    })?;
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
struct Page {
    items: Vec<Rom>,
    #[serde(default)]
    total: Option<u64>,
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

/// The permissions (`scopes`) a RomM access token carries, read from its JWT payload.
/// None when the token is not a readable JWT.
pub fn token_scopes(access_token: &str) -> Option<Vec<String>> {
    use base64::Engine;
    let payload = access_token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(payload.trim_end_matches('=')).ok()?;
    let claims: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let scopes = claims.get("scopes")?;
    Some(match scopes {
        serde_json::Value::String(s) => s.split_whitespace().map(str::to_string).collect(),
        serde_json::Value::Array(a) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        _ => return None,
    })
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

async fn json(auth: &RommAuth, path: &str) -> Option<serde_json::Value> {
    get(auth, path).await.ok()?.json().await.ok()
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
fn screenshots(rom: &serde_json::Value) -> Vec<String> {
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

// ---------- Saves ----------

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

const RESIGN_FOR_SAVES: &str =
    "RomM did not let Romora change your saves. Sign in again from Settings to allow save sync.";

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_urls_stay_on_the_server() {
        let auth = RommAuth { url: "https://romm.home".into(), username: "p".into(), access_token: String::new(), refresh_token: String::new(), access_expires_at: 0, client_token_id: None, sign_in_token: None };
        assert_eq!(api_url(&auth, "/api/roms?limit=1").unwrap().as_str(), "https://romm.home/api/roms?limit=1");
        assert!(api_url(&auth, "@evil.example/x").is_err());
        assert!(api_url(&auth, ".evil.example/x").is_err());
        assert!(api_url(&auth, ":8443/x").is_err());
        assert!(api_url(&auth, "//evil.example/x").is_ok_and(|u| u.host_str() == Some("romm.home")));
    }

    #[test]
    fn parses_times() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2026-12-03T20:37:02Z"), Some(1_796_330_222));
        assert_eq!(parse_time("2026-12-03T20:37:02.123456+00:00"), Some(1_796_330_222));
        assert_eq!(parse_time("2026-12-03T22:37:02+02:00"), Some(1_796_330_222));
        assert_eq!(parse_time("2024-02-29 12:00:00"), Some(1_709_208_000));
        assert_eq!(parse_time("not a time"), None);
    }

    #[test]
    fn screenshots_prefer_the_servers_own_copies() {
        let rom = serde_json::json!({
            "merged_screenshots": ["/assets/romm/resources/roms/1/2/screenshots/0.jpg", "//evil.host/x.jpg", "/assets/romm/resources/roms/1/2/screenshots/0.jpg"],
            "url_screenshots": ["https://images.igdb.com/a.jpg"],
        });
        assert_eq!(screenshots(&rom), vec!["/assets/romm/resources/roms/1/2/screenshots/0.jpg"]);
        let rom = serde_json::json!({ "url_screenshots": ["http://x/a.jpg", "https://images.igdb.com/a.jpg"] });
        assert_eq!(screenshots(&rom), vec!["https://images.igdb.com/a.jpg"]);
        assert!(screenshots(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn parses_saves() {
        let json = r#"[{"id":3,"rom_id":7,"user_id":1,"file_name":"Zelda.srm","emulator":null,
            "file_size_bytes":8192,"updated_at":"2026-12-01T10:00:00+00:00",
            "download_path":"/api/raw/assets/users/x/saves/n64/7/Zelda.srm","missing_from_fs":false,
            "screenshot":null}]"#;
        let saves: Vec<RemoteSave> = serde_json::from_str(json).unwrap();
        assert_eq!(saves[0].file_name, "Zelda.srm");
        assert_eq!(saves[0].emulator, None);
    }

    #[test]
    fn only_typed_http_is_insecure() {
        assert!(has_scheme("HTTP://10.0.0.2"));
        assert!(!has_scheme("10.0.0.2:8080"));
        assert!(is_insecure(&normalize_url("http://10.0.0.2").unwrap()));
        assert!(!is_insecure(&normalize_url("10.0.0.2:8080").unwrap()));
    }

    #[test]
    fn normalizes_urls() {
        assert_eq!(normalize_url("romm.local:8080/").unwrap(), "https://romm.local:8080");
        assert_eq!(normalize_url("http://10.0.0.2/api").unwrap(), "http://10.0.0.2");
        assert!(normalize_url("  ").is_err());
    }

    #[test]
    fn reads_scopes_from_the_token() {
        use base64::Engine;
        let enc = |json: &str| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(json);
        let token = format!("{}.{}.sig", enc(r#"{"alg":"HS256"}"#), enc(r#"{"sub":"pau","scopes":"roms.read firmware.read"}"#));
        assert_eq!(token_scopes(&token).unwrap(), ["roms.read", "firmware.read"]);
        let old = format!("x.{}.sig", enc(r#"{"scopes":"roms.read assets.read"}"#));
        let auth = |t: &str| RommAuth { url: "u".into(), username: "p".into(), access_token: t.into(), refresh_token: String::new(), access_expires_at: 0, client_token_id: None, sign_in_token: None };
        assert!(can_read_firmware(&auth(&token)));
        assert!(!can_read_firmware(&auth(&old)));
        assert!(can_read_firmware(&auth("not-a-jwt")));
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
            sha1_hash: None,
            ra_id: None,
            igdb_id: None,
            rom_user: None,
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
        assert!(page.items[0].rom_user.is_none());
    }

    #[test]
    fn reads_last_played_from_the_list() {
        let json = r#"{"items":[{"id":2,"fs_name":"a.sfc","platform_slug":"snes",
            "rom_user":{"last_played":"2026-11-30T18:04:05","is_main_sibling":true}}]}"#;
        let page: Page = serde_json::from_str(json).unwrap();
        let when = page.items[0].rom_user.as_ref().and_then(|u| u.last_played.as_deref());
        assert_eq!(when, Some("2026-11-30T18:04:05"));
        assert!(when.and_then(parse_time).is_some());
    }

    fn jwt(scopes: &str) -> String {
        use base64::Engine;
        let payload = serde_json::json!({ "scopes": scopes }).to_string();
        format!("h.{}.s", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload))
    }

    #[test]
    fn client_token_drops_me_write_and_needs_it() {
        assert_eq!(client_token_scopes(&jwt("me.read me.write roms.read")), Some(vec!["me.read".to_string(), "roms.read".to_string()]));
        assert_eq!(client_token_scopes(&jwt("me.read roms.read")), None);
        assert_eq!(client_token_scopes("rmm_abc"), None);
    }

    #[test]
    fn client_tokens_never_refresh() {
        let mut auth = RommAuth {
            url: "https://unreachable.invalid".into(),
            username: "p".into(),
            access_token: "rmm_abc".into(),
            refresh_token: String::new(),
            access_expires_at: 0,
            client_token_id: Some(3),
            sign_in_token: None,
        };
        assert!(auth.signed_in());
        let changed = tauri::async_runtime::block_on(ensure_fresh(&mut auth));
        assert_eq!(changed, Ok(false));
    }
}
