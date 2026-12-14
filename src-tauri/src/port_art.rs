//! Pictures for ports on their Store tiles. Nothing is bundled with the app; best first:
//!
//! 1. The cover of the same game in the player's library (RomM or their folder), so a port of
//!    a game they own shows that game's own box art.
//! 2. The port's own pictures from its Addon (`art`): its cover, else its icon, fetched once
//!    and kept in the cover cache.
//!
//! With neither, the tile keeps its drawn placeholder.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::State;

use crate::catalog::{self, Kind, Manifest};
use crate::library::Library;
use crate::titles::same as same_title;
use crate::platforms;
use crate::sources::{artwork, Game, RomSource};

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ArtKind {
    /// The game's box art: fills the tile.
    Cover,
    /// The port's icon or logo: shown on the tile's colour field.
    Logo,
}

#[derive(Debug, Serialize)]
pub struct PortArt {
    pub path: String,
    pub kind: ArtKind,
}

/// Ports of this game that name a picture, in catalog order.
fn ports_with_art<'a>(catalog: &'a [Manifest], platform: &str, title: &str) -> impl Iterator<Item = &'a Manifest> {
    catalog.iter().filter(move |m| {
        m.kind != Kind::Emulator
            && best_art(m).is_some()
            && m.games.iter().any(|g| platforms::same(&g.platform, platform) && g.titles().any(|t| same_title(t, title)))
    })
}

/// The port's own picture for a tile: its cover, else its icon.
fn best_art(m: &Manifest) -> Option<(&str, ArtKind)> {
    match (&m.art.cover, &m.art.icon) {
        (Some(c), _) => Some((c, ArtKind::Cover)),
        (None, Some(i)) => Some((i, ArtKind::Logo)),
        _ => None,
    }
}

/// Cache file for a port's own picture, keeping its type so the webview reads SVGs as SVG.
/// Named after the picture's address too, so an Addon that points elsewhere fetches it again.
fn art_file(lib: &Library, m: &Manifest) -> Option<PathBuf> {
    let (art, _) = best_art(m)?;
    let name = art.split(['?', '#']).next()?.rsplit('/').next()?;
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).filter(|e| matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "svg" | "gif" | "ico")).unwrap_or_else(|| "png".into());
    let tag = sha1_smol::Sha1::from(art).digest().to_string();
    let tag = &tag[..8];
    Some(lib.covers_dir().join(format!("port-{}-{tag}.{ext}", m.id)))
}

/// The library's games, kept for a minute: a Store page asks once per tile, and a folder
/// library would otherwise be scanned for each. The lock makes tiles that ask at once share
/// one scan.
async fn library_games(lib: &Library) -> Option<Vec<Game>> {
    static CACHE: tokio::sync::Mutex<Option<(Instant, Vec<Game>)>> = tokio::sync::Mutex::const_new(None);
    let mut cache = CACHE.lock().await;
    if let Some((_, games)) = cache.as_ref().filter(|(at, _)| at.elapsed() < Duration::from_secs(60)) {
        return Some(games.clone());
    }
    let games = lib.source()?.games(lib, false).await.ok()?;
    *cache = Some((Instant::now(), games.clone()));
    Some(games)
}

async fn library_cover(lib: &Library, platform: &str, title: &str) -> Option<PathBuf> {
    let games = library_games(lib).await?;
    let matches: Vec<&Game> = games
        .iter()
        .filter(|g| g.has_cover && platforms::same(&g.platform, platform) && same_title(&g.name, title))
        .collect();
    // A cover already on disk beats fetching one.
    let game = matches.iter().find(|g| g.cover.is_some()).or(matches.first())?;
    let source = lib.source()?;
    match &game.cover {
        Some(c) => Some(PathBuf::from(c)),
        None => source.cover(lib, &game.id, artwork::ArtSize::Large).await.ok().flatten(),
    }
}

async fn own_art(lib: &Library, m: &Manifest) -> Option<(PathBuf, ArtKind)> {
    let (url, kind) = best_art(m)?;
    let file = art_file(lib, m)?;
    if !file.is_file() {
        let bytes = artwork::fetch_image(&crate::http::client(), reqwest::Url::parse(url).ok()?).await.ok()??;
        artwork::store(&file, &bytes).await.ok()?;
    }
    Some((file, kind))
}

/// The picture for a ported game's Store tile, if one can be found.
#[tauri::command]
pub async fn port_art(lib: State<'_, Library>, platform: String, title: String) -> Result<Option<PortArt>, String> {
    let as_string = |p: PathBuf| p.to_string_lossy().into_owned();
    if let Some(p) = library_cover(&lib, &platform, &title).await {
        return Ok(Some(PortArt { path: as_string(p), kind: ArtKind::Cover }));
    }
    let catalog = catalog::all();
    for m in ports_with_art(&catalog, &platform, &title) {
        if let Some((p, kind)) = own_art(&lib, m).await {
            return Ok(Some(PortArt { path: as_string(p), kind }));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_ports_of_the_game_with_a_picture() {
        use crate::catalog::tests::entry;
        use serde_json::json;
        let port = |repo: &str, title: &str, art: serde_json::Value| {
            entry(json!({ "id": repo, "name": repo, "kind": "port", "source": { "repo": repo }, "art": art, "games": [{ "platform": "n64", "title": title }] }))
        };
        let catalog = vec![
            port("o/a", "Star Fox 64", json!({ "icon": "https://x.org/a.png" })),
            port("o/b", "Star Fox 64", json!({})),
            port("o/c", "Banjo-Kazooie", json!({ "icon": "https://x.org/c.png" })),
        ];
        let ids: Vec<_> = ports_with_art(&catalog, "n64", "star fox 64").map(|m| m.source.repo.as_str()).collect();
        assert_eq!(ids, ["o/a"]);
        assert_eq!(best_art(&catalog[0]).map(|(_, k)| k), Some(ArtKind::Logo));
    }
}
