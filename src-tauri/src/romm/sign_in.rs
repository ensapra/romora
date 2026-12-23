//! Signing in: a client token that never expires where the server has them, else OAuth tokens
//! that are refreshed.


use reqwest::StatusCode;
use serde::Deserialize;

use crate::config::RommAuth;

use super::{api_url, get, http, http_bounded, json, short_error};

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
pub(super) fn client_token_scopes(access_token: &str) -> Option<Vec<String>> {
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

pub(super) const RESIGN_FOR_SAVES: &str =
    "RomM did not let Romora change your saves. Sign in again from Settings to allow save sync.";
