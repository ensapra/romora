//! Every way to play a game (recomps and emulators), ranked for the player.

use std::collections::HashSet;

use serde::Serialize;

use crate::catalog::{Kind, Manifest, Method, Rating, Tier};
use crate::platforms;
use crate::settings::{PreferredKind, Settings};

/// A game in the player's library.
#[derive(Debug, Clone)]
pub struct Game {
    /// RomM platform slug, e.g. `n64`.
    pub platform: String,
    pub title: String,
    /// SHA-1 of the ROM, lowercase hex, when known.
    pub sha1: Option<String>,
    /// IGDB game id, when RomM matched the game.
    pub igdb: Option<u64>,
}

/// The player's own picks, which rank ahead of the sources' ratings.
#[derive(Debug, Clone, Default)]
pub struct Mine {
    /// Project ids marked as favourite (on this device or starred on GitHub).
    pub favourites: HashSet<String>,
}

/// A source rating as a Bayesian average, so one 5-star review doesn't beat many 4.5s.
fn weighted(r: Option<Rating>) -> f32 {
    const PRIOR_MEAN: f32 = 3.0;
    const PRIOR_COUNT: f32 = 5.0;
    let (score, count) = r.map_or((0.0, 0.0), |r| (r.score.clamp(0.0, 5.0), r.count as f32));
    (score * count + PRIOR_MEAN * PRIOR_COUNT) / (count + PRIOR_COUNT)
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayOption {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Ports: recomp, decomp or runtime.
    pub method: Option<Method>,
    /// The source's own rating, when it has one.
    pub rating: Option<Rating>,
    pub tier: Option<Tier>,
    /// True for the top option, which "Play" uses.
    pub recommended: bool,
    pub favourite: bool,
    /// Whether its in-game saves sync with RomM on this device, and why not.
    pub saves: crate::save_support::SaveSupport,
    /// What Romora can do with it here.
    pub support: crate::catalog::Support,
    /// The Addon it installs from.
    pub addon: String,
}

pub fn same_title(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    norm(a) == norm(b)
}

fn plays(manifest: &Manifest, game: &Game) -> bool {
    match manifest.kind {
        Kind::Emulator => manifest.systems.iter().any(|s| platforms::same(s, &game.platform)),
        Kind::Port => manifest.games.iter().any(|g| {
            platforms::same(&g.platform, &game.platform)
                && match (&game.sha1, g.sha1.is_empty()) {
                    (Some(hash), false) => g.sha1.iter().any(|h| h.eq_ignore_ascii_case(hash)),
                    // The same IGDB game, or the same title.
                    _ => (g.igdb.is_some() && g.igdb == game.igdb) || same_title(&g.title, &game.title),
                }
        }),
    }
}

/// All entries that can play `game` on `platform`, best first.
///
/// Order: the player's preferred ids, then favourites, then the preferred kind, then the
/// sources' ratings, then the tier (so unrated options are not just alphabetical), then
/// how many players the source counts.
pub fn for_game(game: &Game, catalog: &[Manifest], mine: &Mine, settings: &Settings, platform: &str) -> Vec<PlayOption> {
    let mut found: Vec<&Manifest> = catalog.iter().filter(|m| m.build_for(platform).is_some() && plays(m, game)).collect();
    let pinned = |id: &str| settings.preferred_ids.iter().position(|p| p == id).unwrap_or(usize::MAX);
    // Unrated options sit between Playable (B) and Rough (C): an emulator is a safer bet than
    // a rough port, but not than a complete one.
    let tier_rank = |t: Option<Tier>| match t {
        Some(Tier::S) => 0,
        Some(Tier::A) => 1,
        Some(Tier::B) => 2,
        None => 3,
        Some(Tier::C) => 4,
        Some(Tier::D) => 5,
    };
    let kind_rank = |k: Kind| match (settings.preferred_kind, k) {
        (PreferredKind::Recomps, Kind::Port) | (PreferredKind::Emulators, Kind::Emulator) => 0,
        (PreferredKind::BestRated, _) => 0,
        _ => 1,
    };
    let fav = |id: &str| !mine.favourites.contains(id);
    // The most compatible ways to play first: installs here, saves sync, Play starts the game,
    // setup (`Support::score`).
    let full = |m: &Manifest| std::cmp::Reverse(m.support(platform).score());
    found.sort_by(|a, b| {
        pinned(&a.id)
            .cmp(&pinned(&b.id))
            .then(fav(&a.id).cmp(&fav(&b.id)))
            .then(full(a).cmp(&full(b)))
            .then(kind_rank(a.kind).cmp(&kind_rank(b.kind)))
            .then(weighted(b.rating).total_cmp(&weighted(a.rating)))
            .then(tier_rank(a.tier).cmp(&tier_rank(b.tier)))
            .then(b.popularity.unwrap_or(0).cmp(&a.popularity.unwrap_or(0)))
            .then(a.name.cmp(&b.name))
    });
    found
        .into_iter()
        .enumerate()
        .map(|(i, m)| PlayOption {
            id: m.id.clone(),
            name: m.name.clone(),
            kind: m.kind,
            method: m.method,
            rating: m.rating,
            tier: m.tier,
            recommended: i == 0,
            favourite: mine.favourites.contains(&m.id),
            saves: crate::save_support::for_game(m, platform, &game.platform),
            support: m.support(platform),
            addon: m.addon.clone(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests::entry;
    use serde_json::json;

    fn catalog() -> Vec<Manifest> {
        let build = json!([{ "platform": "windows-x86_64", "asset": "\\.zip$" }]);
        // Started with the ROM, so it's as supported as the emulators.
        let port_build = json!([{ "platform": "windows-x86_64", "asset": "\\.zip$", "args": ["{rom}"] }]);
        vec![
            entry(json!({ "id": "mm", "name": "MM Recomp", "kind": "port", "source": { "repo": "a/mm" },
                "games": [{ "platform": "n64", "title": "The Legend of Zelda: Majora's Mask" }], "builds": port_build })),
            entry(json!({ "id": "n64", "name": "N64 Emu", "kind": "emulator", "systems": ["n64"], "source": { "repo": "a/emu" }, "builds": build })),
            entry(json!({ "id": "psx", "name": "PSX Emu", "kind": "emulator", "systems": ["psx"], "source": { "repo": "a/psx" }, "builds": build })),
        ]
    }

    fn mm() -> Game {
        Game { platform: "n64".into(), title: "Legend of Zelda, The: Majora's Mask".into(), sha1: None, igdb: None }
    }

    fn ids(opts: &[PlayOption]) -> Vec<&str> {
        opts.iter().map(|o| o.id.as_str()).collect()
    }

    fn run(cat: &[Manifest], mine: &Mine, settings: &Settings) -> Vec<PlayOption> {
        let mut game = mm();
        game.title = "The Legend of Zelda: Majora's Mask".into();
        for_game(&game, cat, mine, settings, "windows-x86_64")
    }

    #[test]
    fn lists_ports_and_emulators_for_the_game() {
        let mut game = mm();
        game.title = "the legend of zelda majoras mask".into();
        let mut got = ids(&for_game(&game, &catalog(), &Mine::default(), &Settings::default(), "windows-x86_64")).into_iter().map(String::from).collect::<Vec<_>>();
        got.sort();
        assert_eq!(got, ["a--emu", "a--mm"]);
    }

    #[test]
    fn the_sources_rating_wins_by_default() {
        let mut cat = catalog();
        cat[0].rating = Some(Rating { score: 3.0, count: 200 });
        cat[1].rating = Some(Rating { score: 4.6, count: 80 });
        let opts = run(&cat, &Mine::default(), &Settings::default());
        assert_eq!(ids(&opts), ["a--emu", "a--mm"]);
        assert!(opts[0].recommended);
    }

    #[test]
    fn preferred_kind_and_favourites_beat_ratings() {
        let mut cat = catalog();
        cat[0].rating = Some(Rating { score: 5.0, count: 900 });
        let settings = Settings { preferred_kind: PreferredKind::Emulators, ..Default::default() };
        assert_eq!(ids(&run(&cat, &Mine::default(), &settings)), ["a--emu", "a--mm"]);
        let fav = Mine { favourites: HashSet::from(["a--emu".to_string()]) };
        let opts = run(&cat, &fav, &Settings::default());
        assert_eq!(ids(&opts), ["a--emu", "a--mm"]);
        assert!(opts[0].favourite);
    }

    #[test]
    fn tier_breaks_ties_between_unrated_options() {
        let mut cat = catalog();
        cat[0].tier = Some(Tier::C);
        assert_eq!(ids(&run(&cat, &Mine::default(), &Settings::default())), ["a--emu", "a--mm"]);
        cat[0].tier = Some(Tier::A);
        assert_eq!(ids(&run(&cat, &Mine::default(), &Settings::default())), ["a--mm", "a--emu"]);
    }

    #[test]
    fn a_port_is_found_by_the_igdb_id_whatever_the_title_says() {
        let mut cat = catalog();
        cat[0].games[0].igdb = Some(1030);
        let game = Game { platform: "n64".into(), title: "Mujura no Kamen".into(), sha1: None, igdb: Some(1030) };
        let got = for_game(&game, &cat, &Mine::default(), &Settings::default(), "windows-x86_64");
        assert!(ids(&got).contains(&"a--mm"));
        let other = Game { igdb: Some(1), ..game };
        assert!(!ids(&for_game(&other, &cat, &Mine::default(), &Settings::default(), "windows-x86_64")).contains(&"a--mm"));
    }

    #[test]
    fn fully_supported_options_come_first() {
        let mut cat = catalog();
        // A port Play can only open (pick the game in its menu) sinks below a direct start,
        // however well rated.
        cat[0].builds[0].args = None;
        cat[0].rating = Some(Rating { score: 5.0, count: 900 });
        assert_eq!(ids(&run(&cat, &Mine::default(), &Settings::default())), ["a--emu", "a--mm"]);
    }

    #[test]
    fn missing_build_for_platform_is_skipped() {
        assert!(for_game(&mm(), &catalog(), &Mine::default(), &Settings::default(), "android").is_empty());
    }
}
