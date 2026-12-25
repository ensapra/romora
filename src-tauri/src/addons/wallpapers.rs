//! Authenticated landscape artwork, and SteamGridDB's covers for games other sources lack. The UI receives stable, credential-free lookup URLs;
//! web_pictures resolves them lazily and keeps the resulting image in its offline cache.
use std::sync::RwLock;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::manifest::{Manifest, WallpaperProvider};
use crate::locks::RwLockExt;

const MARK: &str = "romora-wallpaper";
const MAX_JSON: usize = 4 * 1024 * 1024;
static ENABLED: RwLock<Vec<Manifest>> = RwLock::new(Vec::new());
// One lookup at a time respects ScreenScraper's basic account concurrency and IGDB limits.
static LOOKUPS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
static TOKEN: tokio::sync::Mutex<Option<Token>> = tokio::sync::Mutex::const_new(None);
struct Token { client: String, secret: String, value: String, expires: Instant }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Query { pub console: String, pub title: String, #[serde(default)] pub igdb: Option<u64>,
    /// An upright cover instead of a wallpaper (SteamGridDB only).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")] pub cover: bool }
impl Query {
    fn valid(&self) -> bool { !self.title.trim().is_empty() && self.title.len() <= 512 && self.console.len() <= 100 }
}

pub fn set(manifests: &[Manifest]) { *ENABLED.write_locked() = manifests.to_vec(); }
fn provider(m: &Manifest) -> WallpaperProvider { m.wallpapers.as_ref().expect("wallpaper manifest").provider }
fn fields(p: WallpaperProvider) -> &'static [&'static str] {
    match p {
        WallpaperProvider::Steamgriddb => &["api-key"],
        WallpaperProvider::Igdb => &["client-id", "client-secret"],
        WallpaperProvider::Screenscraper => &["dev-id", "dev-password", "username", "password"],
    }
}
fn field<'a>(f: &'a Map<String, Value>, key: &str) -> &'a str { f.get(key).and_then(Value::as_str).unwrap_or_default() }
fn configured(m: &Manifest, f: &Map<String, Value>) -> bool { fields(provider(m)).iter().all(|key| !field(f, key).trim().is_empty()) }
fn endpoint(p: WallpaperProvider) -> &'static str {
    match p {
        WallpaperProvider::Steamgriddb => "https://www.steamgriddb.com/api/v2/",
        WallpaperProvider::Igdb => "https://api.igdb.com/v4/",
        WallpaperProvider::Screenscraper => "https://api.screenscraper.fr/api2/",
    }
}
fn lookup(m: &Manifest, q: &Query) -> String {
    let enc = super::script::url_encode;
    format!("{}#{MARK}={}&game={}", endpoint(provider(m)), enc(&m.id), enc(&serde_json::to_string(q).unwrap_or_default()))
}

/// Enabled, configured sources only. A missing key never produces a cached artwork miss.
pub fn urls(q: &Query) -> Vec<String> {
    if !q.valid() { return Vec::new(); }
    ENABLED.read_locked().iter().filter(|m| configured(m, &super::fields_of(&m.id))).map(|m| lookup(m, q)).collect()
}

/// SteamGridDB, once it is switched on and has its key.
fn covers_manifest() -> Option<Manifest> {
    ENABLED.read_locked().iter().find(|m| provider(m) == WallpaperProvider::Steamgriddb && configured(m, &super::fields_of(&m.id))).cloned()
}
pub fn gives_covers() -> bool { covers_manifest().is_some() }
pub fn covers_name() -> Option<(String, String)> { covers_manifest().map(|m| (m.id, m.name)) }
/// The lookup address for a game's cover, with the source giving it.
pub fn cover_url(console: &str, title: &str) -> Option<(String, String)> {
    let q = Query { console: console.into(), title: title.into(), igdb: None, cover: true };
    covers_manifest().filter(|_| q.valid()).map(|m| (m.id.clone(), lookup(&m, &q)))
}

pub async fn found(url: &str) -> Option<Result<Vec<String>, String>> {
    let parsed = reqwest::Url::parse(url).ok()?;
    let fragment = parsed.fragment()?;
    if !fragment.starts_with(&format!("{MARK}=")) { return None; }
    let pairs = reqwest::Url::parse(&format!("lookup:?{fragment}")).ok()?;
    let get = |key: &str| pairs.query_pairs().find(|(k, _)| k == key).map(|(_, v)| v.into_owned());
    let id = get(MARK)?;
    let query: Query = serde_json::from_str(&get("game")?).ok()?;
    if !query.valid() { return Some(Err("Invalid wallpaper query".into())); }
    let manifest = ENABLED.read_locked().iter().find(|m| m.id == id).cloned();
    let Some(m) = manifest else { return Some(Err("Wallpaper source is disabled".into())); };
    if url.split('#').next() != Some(endpoint(provider(&m))) { return Some(Err("Invalid wallpaper source".into())); }
    let f = super::fields_of(&id);
    if !configured(&m, &f) { return Some(Err("Wallpaper source needs setting up".into())); }
    let _turn = LOOKUPS.acquire().await.ok()?;
    Some(resolve(&m, &f, &query).await)
}

fn client() -> reqwest::Client {
    // Authenticated API requests never follow redirects, including within a provider's CDN.
    reqwest::Client::builder().user_agent(crate::http::USER_AGENT).timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none()).build().expect("wallpaper client builds")
}
async fn json(request: reqwest::RequestBuilder) -> Result<Value, String> {
    // Never return reqwest's URL-bearing errors: ScreenScraper authenticates in query parameters.
    let mut res = request.send().await.map_err(|_| "Wallpaper service could not be reached".to_string())?;
    if !res.status().is_success() { return Err(format!("Wallpaper service returned HTTP {}", res.status().as_u16())); }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| "Wallpaper response was interrupted".to_string())? {
        if bytes.len() + chunk.len() > MAX_JSON { return Err("Wallpaper response is too large".into()); }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| "Wallpaper service returned an invalid response".into())
}
fn array(value: &Value) -> &[Value] { value.as_array().map(Vec::as_slice).unwrap_or_default() }
fn text<'a>(v: &'a Value, key: &str) -> &'a str { v.get(key).and_then(Value::as_str).unwrap_or_default() }
fn same_platform(name: &str, console: &str) -> bool {
    crate::platforms::canonical(name).is_some_and(|p| Some(p) == crate::platforms::canonical(console))
}
fn size(v: &Value) -> (f64, f64) {
    let number = |key| v.get(key).and_then(|n| n.as_f64().or_else(|| n.as_str()?.parse().ok())).unwrap_or(0.0);
    (number("width"), number("height"))
}
fn upright(v: &Value) -> bool {
    let (w, h) = size(v);
    w >= 300.0 && h > w
}
fn landscape(v: &Value) -> bool {
    let (w, h) = size(v);
    w >= 960.0 && h > 0.0 && w / h >= 1.4
}
fn safe_images(m: &Manifest, urls: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for url in urls {
        if m.allowed(&url).is_ok() && !out.contains(&url) { out.push(url); }
        if out.len() == 8 { break; }
    }
    out
}

async fn resolve(m: &Manifest, f: &Map<String, Value>, q: &Query) -> Result<Vec<String>, String> {
    let http = client();
    let urls = match provider(m) {
        WallpaperProvider::Steamgriddb => {
            let url = format!("{}search/autocomplete/{}", endpoint(provider(m)), super::script::url_encode(&q.title));
            let games = json(http.get(m.allowed(&url)?).bearer_auth(field(f, "api-key"))).await?;
            let Some(id) = steam_game(&games, &q.title) else { return Ok(Vec::new()); };
            let kind = if q.cover { "grids" } else { "heroes" };
            // Upright covers only: the site's own sizes for them.
            let sizes = if q.cover { "&dimensions=600x900,342x482,660x930" } else { "" };
            let url = format!("{}{kind}/game/{id}?types=static&nsfw=false&humor=false{sizes}", endpoint(provider(m)));
            let images = json(http.get(m.allowed(&url)?).bearer_auth(field(f, "api-key"))).await?;
            steam_images(&images, if q.cover { upright } else { landscape })
        }
        WallpaperProvider::Igdb => {
            let token = igdb_token(m, f).await?;
            let select = q.igdb.filter(|id| *id > 0).map(|id| format!("where id = {id};"))
                .unwrap_or_else(|| format!("search {};", serde_json::to_string(&q.title).unwrap_or_default()));
            let body = format!("fields id,name,alternative_names.name,platforms.name,artworks.image_id,artworks.width,artworks.height; {select} limit 20;");
            let answer = json(http.post(m.allowed("https://api.igdb.com/v4/games")?).header("Client-ID", field(f, "client-id")).header("Content-Type", "text/plain").bearer_auth(token).body(body)).await?;
            igdb_images(&answer, q)
        }
        WallpaperProvider::Screenscraper => {
            let url = screen_url(m, f, "jeuRecherche.php")?;
            let answer = json(http.get(url).query(&[("recherche", q.title.as_str())])).await?;
            screen_images(&answer, q)
        }
    };
    Ok(safe_images(m, urls))
}

fn steam_game(answer: &Value, title: &str) -> Option<u64> {
    // Ambiguous exact names (e.g. remakes) are skipped instead of choosing another game's art.
    let matches: Vec<_> = array(&answer["data"]).iter().filter(|g| crate::titles::same(text(g, "name"), title)).collect();
    (matches.len() == 1).then(|| matches[0]["id"].as_u64()).flatten()
}
fn steam_images(answer: &Value, shape: fn(&Value) -> bool) -> Vec<String> {
    let mut images: Vec<_> = array(&answer["data"]).iter().filter(|v| shape(v) && v["nsfw"] != true && v["humor"] != true).collect();
    images.sort_by_key(|v| std::cmp::Reverse(v["score"].as_i64().unwrap_or(0)));
    images.into_iter().map(|v| text(v, "url").to_string()).collect()
}
fn igdb_images(answer: &Value, q: &Query) -> Vec<String> {
    let matches: Vec<_> = array(answer).iter().filter(|g| {
        if let Some(id) = q.igdb.filter(|id| *id > 0) { return g["id"].as_u64() == Some(id); }
        (crate::titles::same(text(g, "name"), &q.title) || array(&g["alternative_names"]).iter().any(|a| crate::titles::same(text(a, "name"), &q.title)))
            && array(&g["platforms"]).iter().any(|p| same_platform(text(p, "name"), &q.console))
    }).collect();
    if matches.len() != 1 { return Vec::new(); }
    array(&matches[0]["artworks"]).iter().filter(|v| landscape(v)).filter_map(|v| {
        let id = text(v, "image_id");
        (!id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then(|| format!("https://images.igdb.com/igdb/image/upload/t_1080p/{id}.jpg"))
    }).collect()
}
// ScreenScraper JSON uses arrays of {text, region}; older responses use maps of nom_xx.
fn labels(v: &Value) -> Vec<&str> {
    match v {
        Value::Array(a) => a.iter().filter_map(|v| v["text"].as_str()).collect(),
        Value::Object(o) => o.values().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}
fn screen_images(answer: &Value, q: &Query) -> Vec<String> {
    let matches: Vec<_> = array(&answer["response"]["jeux"]).iter().filter(|g| {
        let system = &g["systeme"];
        [text(system, "text"), text(system, "nom")].iter().any(|name| same_platform(name, &q.console))
            && labels(&g["noms"]).into_iter().chain([text(g, "nom")]).any(|name| crate::titles::same(name, &q.title))
    }).collect();
    if matches.len() != 1 { return Vec::new(); }
    let media = &matches[0]["medias"];
    let mut urls: Vec<_> = array(media).iter().filter(|v| text(v, "type") == "fanart" && (landscape(v) || (v["width"].is_null() && v["height"].is_null()))).map(|v| text(v, "url").to_string()).collect();
    // Legacy maps don't supply dimensions; the fanart category itself is a wallpaper.
    if let Some(url) = media.get("media_fanart").and_then(Value::as_str) { urls.push(url.to_string()); }
    urls
}
async fn igdb_token(m: &Manifest, f: &Map<String, Value>) -> Result<String, String> {
    let mut cached = TOKEN.lock().await;
    let (id, secret) = (field(f, "client-id"), field(f, "client-secret"));
    if let Some(token) = cached.as_ref().filter(|t| t.client == id && t.secret == secret && t.expires > Instant::now()) { return Ok(token.value.clone()); }
    let answer = json(client().post(m.allowed("https://id.twitch.tv/oauth2/token")?).form(&[("client_id", id), ("client_secret", secret), ("grant_type", "client_credentials")])).await?;
    let value = text(&answer, "access_token").to_string();
    if value.is_empty() { return Err("Twitch did not return an access token".into()); }
    let lifetime = answer["expires_in"].as_u64().unwrap_or(0).min(60 * 86400).saturating_sub(60);
    *cached = Some(Token { client: id.to_string(), secret: secret.to_string(), value: value.clone(), expires: Instant::now() + Duration::from_secs(lifetime) });
    Ok(value)
}
fn screen_url(m: &Manifest, f: &Map<String, Value>, path: &str) -> Result<reqwest::Url, String> {
    let mut url = m.allowed(&format!("{}{path}", endpoint(WallpaperProvider::Screenscraper)))?;
    url.query_pairs_mut().extend_pairs([("devid", field(f, "dev-id")), ("devpassword", field(f, "dev-password")), ("ssid", field(f, "username")), ("sspassword", field(f, "password")), ("softname", "Romora"), ("output", "json")]);
    Ok(url)
}

/// A real authentication check, rather than reporting success for a provider with no catalog.
pub async fn check(id: &str) -> Result<(), String> {
    let m = ENABLED.read_locked().iter().find(|m| m.id == id).cloned().ok_or("Enable this wallpaper source first")?;
    let f = super::fields_of(id);
    if !configured(&m, &f) { return Err("Fill in this source's credentials first".into()); }
    let _turn = LOOKUPS.acquire().await.map_err(|_| "Wallpaper service is busy")?;
    let http = client();
    match provider(&m) {
        WallpaperProvider::Steamgriddb => {
            let a = json(http.get(m.allowed("https://www.steamgriddb.com/api/v2/search/autocomplete/Zelda")?).bearer_auth(field(&f, "api-key"))).await?;
            if a["success"] != true { return Err("SteamGridDB did not accept the API key".into()); }
        }
        WallpaperProvider::Igdb => {
            let token = igdb_token(&m, &f).await?;
            let a = json(http.post(m.allowed("https://api.igdb.com/v4/games")?).header("Client-ID", field(&f, "client-id")).header("Content-Type", "text/plain").bearer_auth(token).body("fields id; limit 1;")).await?;
            if !a.is_array() { return Err("IGDB did not accept the application credentials".into()); }
        }
        WallpaperProvider::Screenscraper => {
            let a = json(http.get(screen_url(&m, &f, "ssuserInfos.php")?)).await?;
            if !a["response"]["ssuser"].is_object() { return Err("ScreenScraper did not accept the account credentials".into()); }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn query() -> Query { Query { title: "The Legend of Zelda: The Minish Cap".into(), console: "gba".into(), igdb: None, cover: false } }
    fn manifest(id: &str) -> Manifest {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = if root.ends_with("src-tauri") { root.join("..") } else { root.join("../..") };
        Manifest::parse(&std::fs::read_to_string(root.join(format!("addons/{id}/addon.json"))).unwrap()).unwrap()
    }
    #[test]
    fn all_providers_are_valid_and_require_secure_credentials() {
        for id in ["steamgriddb", "igdb", "screenscraper"] {
            let m = manifest(id);
            assert!(m.has(super::super::manifest::Capability::Wallpapers));
            assert!(!configured(&m, &Map::new()));
            let f = fields(provider(&m)).iter().map(|id| (id.to_string(), json!("secret"))).collect();
            assert!(configured(&m, &f));
            assert!(m.fields.iter().all(|f| f.required && f.kind == super::super::manifest::FieldKind::Secret));
            let url = lookup(&m, &query());
            assert!(!url.contains("secret"));
            assert!(url.contains(MARK));
        }
    }
    #[test]
    fn steam_requires_a_unique_exact_game_and_selects_wide_heroes() {
        assert_eq!(steam_game(&json!({"data":[{"id":1,"name":"Zelda"},{"id":2,"name":"Zelda II"}]}), "Zelda"), Some(1));
        assert_eq!(steam_game(&json!({"data":[{"id":1,"name":"Zelda"},{"id":2,"name":"Zelda"}]}), "Zelda"), None);
        assert_eq!(steam_game(&json!({"data":[{"id":1,"name":"Zelda II"}]}), "Zelda"), None);
        let answer = json!({"data":[
            {"url":"wide-low","width":1920,"height":1080,"score":1},
            {"url":"cover","width":600,"height":900,"score":100},
            {"url":"wide-high","width":3840,"height":2160,"score":20},
            {"url":"tiny","width":320,"height":180}
        ]});
        assert_eq!(steam_images(&answer, landscape), vec!["wide-high", "wide-low"]);
        assert_eq!(steam_images(&answer, upright), vec!["cover"], "a cover lookup takes only upright art");
    }
    #[test]
    fn igdb_matches_platforms_or_known_ids_and_uses_artworks_only() {
        let answer = json!([
            {"id":1,"name":"The Legend of Zelda: The Minish Cap","platforms":[{"name":"Game Boy Advance"}],
             "artworks":[{"image_id":"wallpaper","width":1920,"height":1080},{"image_id":"portrait","width":1080,"height":1920}],
             "screenshots":[{"image_id":"screenshot","width":1920,"height":1080}]},
            {"id":2,"name":"The Legend of Zelda: The Minish Cap","platforms":[{"name":"Nintendo Switch"}],"artworks":[{"image_id":"wrong_console","width":1920,"height":1080}]}
        ]);
        let expected = vec!["https://images.igdb.com/igdb/image/upload/t_1080p/wallpaper.jpg"];
        assert_eq!(igdb_images(&answer, &query()), expected);
        let mut q = query(); q.igdb = Some(1); q.console = "unknown".into();
        assert_eq!(igdb_images(&answer, &q), expected);
        q.igdb = Some(999); assert!(igdb_images(&answer, &q).is_empty());
    }
    #[test]
    fn screenscraper_uses_fanart_for_the_matching_console() {
        let answer = json!({"response":{"jeux":[
            {"systeme":{"text":"Game Boy Advance"},"noms":[{"region":"us","text":"The Legend of Zelda: The Minish Cap"}],"medias":[
                {"type":"fanart","url":"wallpaper","width":"1920","height":"1080"},
                {"type":"ss","url":"screenshot","width":"1920","height":"1080"},
                {"type":"box-2D","url":"cover","width":1920,"height":1080}]},
            {"systeme":{"nom":"Nintendo Switch"},"nom":"The Legend of Zelda: The Minish Cap","medias":{"media_fanart":"wrong_console"}}
        ]}});
        assert_eq!(screen_images(&answer, &query()), vec!["wallpaper"]);
        let legacy = json!({"response":{"jeux":[{"systeme":{"nom":"Game Boy Advance"},"noms":{"nom_us":"The Legend of Zelda: The Minish Cap"},"medias":{"media_fanart":"old_wallpaper","media_screenshot":"not_this"}}]}});
        assert_eq!(screen_images(&legacy, &query()), vec!["old_wallpaper"]);
    }
    #[test]
    fn responses_cannot_choose_arbitrary_hosts_or_insecure_urls() {
        let m = manifest("igdb");
        assert_eq!(safe_images(&m, vec!["https://evil.example/a.jpg".into(), "http://images.igdb.com/a.jpg".into(), "https://images.igdb.com/a.jpg".into()]), vec!["https://images.igdb.com/a.jpg"]);
        assert!(igdb_images(&json!({"error":"unauthorized"}), &query()).is_empty());
        assert!(screen_images(&json!(null), &query()).is_empty());
        assert!(!Query { title: "".into(), console: "gba".into(), igdb: None, cover: false }.valid());
    }
    #[tokio::test]
    async fn lookup_rejects_disabled_sources_and_forged_endpoints_without_requests() {
        let m = manifest("igdb");
        set(&[m.clone()]);
        let url = lookup(&m, &query());
        assert!(found(&url.replace("https://api.igdb.com/v4/", "https://evil.example/")).await.unwrap().is_err());
        set(&[]);
        assert!(found(&url).await.unwrap().is_err());
        assert!(found("https://images.igdb.com/image.jpg").await.is_none());
    }
    #[tokio::test]
    async fn http_errors_do_not_expose_credentials_in_query_parameters() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0; 4096]; stream.read(&mut request).unwrap();
            stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        let err = json(client().get(format!("http://{addr}/?devpassword=do-not-leak"))).await.unwrap_err();
        assert!(err.contains("401")); assert!(!err.contains("do-not-leak"));
        server.join().unwrap();
    }
}
