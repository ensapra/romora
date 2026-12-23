use super::*;
use super::firmware::can_read_firmware;
use super::roms::{Page, screenshots};
use super::server::{has_scheme, is_insecure};
use super::sign_in::{client_token_scopes, token_scopes};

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
