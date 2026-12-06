//! Every way to play a game (recomps and emulators), ranked for the player.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::catalog::{Kind, Manifest, Method, Tier};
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
}

/// Community rating of a catalog entry.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Score {
    /// Average rating, 0.0 to 5.0.
    pub average: f32,
    pub votes: u32,
}

impl Score {
    /// Bayesian average so a single 5-star vote does not beat many 4.5s.
    fn weighted(self) -> f32 {
        const PRIOR_MEAN: f32 = 3.0;
        const PRIOR_VOTES: f32 = 5.0;
        let v = self.votes as f32;
        (self.average * v + PRIOR_MEAN * PRIOR_VOTES) / (v + PRIOR_VOTES)
    }
}

/// A player's vote on one way to play one game.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Vote {
    Up,
    Down,
    #[default]
    None,
}

/// The player's own picks, which rank ahead of community scores.
#[derive(Debug, Clone, Default)]
pub struct Mine {
    /// Catalog ids marked as favourite (on this device or starred on GitHub).
    pub favourites: HashSet<String>,
    /// The player's votes for this game, by catalog id.
    pub votes: HashMap<String, Vote>,
}

impl Mine {
    fn rank(&self, id: &str) -> u8 {
        match self.votes.get(id).copied().unwrap_or_default() {
            Vote::Down => 2,
            _ if self.favourites.contains(id) => 0,
            Vote::Up => 0,
            Vote::None => 1,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PlayOption {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    /// Ports: recomp, decomp or runtime.
    pub method: Option<Method>,
    pub score: Score,
    /// Ports: RecompHaven's quality tier, when it lists the port.
    pub tier: Option<Tier>,
    /// True for the top option, which "Play" uses.
    pub recommended: bool,
    pub favourite: bool,
    pub my_vote: Vote,
    /// Whether its in-game saves sync with RomM on this device, and why not.
    pub saves: crate::save_support::SaveSupport,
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
                    _ => same_title(&g.title, &game.title),
                }
        }),
    }
}

/// All catalog entries that can play `game` on `platform`, best first.
///
/// Order: the player's preferred ids, then their own picks (favourites and 👍 first,
/// 👎 last), then the preferred kind, then community score, then RecompHaven's quality tier
/// (so options nobody has rated yet are not just alphabetical).
pub fn for_game(
    game: &Game,
    catalog: &[Manifest],
    scores: &HashMap<String, Score>,
    mine: &Mine,
    settings: &Settings,
    platform: &str,
) -> Vec<PlayOption> {
    let mut found: Vec<(&Manifest, Score)> = catalog
        .iter()
        .filter(|m| m.build_for(platform).is_some() && plays(m, game))
        .map(|m| (m, scores.get(&m.id).copied().unwrap_or_default()))
        .collect();

    let pinned = |id: &str| {
        settings
            .preferred_ids
            .iter()
            .position(|p| p == id)
            .unwrap_or(usize::MAX)
    };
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

    found.sort_by(|(a, sa), (b, sb)| {
        pinned(&a.id)
            .cmp(&pinned(&b.id))
            .then(mine.rank(&a.id).cmp(&mine.rank(&b.id)))
            .then(kind_rank(a.kind).cmp(&kind_rank(b.kind)))
            .then(sb.weighted().total_cmp(&sa.weighted()))
            .then(tier_rank(a.tier).cmp(&tier_rank(b.tier)))
            .then(a.name.cmp(&b.name))
    });

    found
        .into_iter()
        .enumerate()
        .map(|(i, (m, score))| PlayOption {
            id: m.id.clone(),
            name: m.name.clone(),
            kind: m.kind,
            method: m.method,
            score,
            tier: m.tier,
            recommended: i == 0,
            favourite: mine.favourites.contains(&m.id),
            my_vote: mine.votes.get(&m.id).copied().unwrap_or_default(),
            saves: crate::save_support::of(m, platform),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(text: &str) -> Manifest {
        Manifest::parse(text).unwrap()
    }

    fn catalog() -> Vec<Manifest> {
        vec![
            manifest(
                r#"
                id = "mm-recomp"
                name = "MM Recomp"
                kind = "recomp"
                [source]
                github = "a/mm"
                [[games]]
                platform = "n64"
                title = "The Legend of Zelda: Majora's Mask"
                [[builds]]
                platform = "windows-x86_64"
                asset = '\.zip$'
                "#,
            ),
            manifest(
                r#"
                id = "n64-emu"
                name = "N64 Emu"
                kind = "emulator"
                systems = ["n64"]
                [source]
                github = "a/emu"
                [[builds]]
                platform = "windows-x86_64"
                asset = '\.zip$'
                "#,
            ),
            manifest(
                r#"
                id = "psx-emu"
                name = "PSX Emu"
                kind = "emulator"
                systems = ["psx"]
                [source]
                github = "a/psx"
                [[builds]]
                platform = "windows-x86_64"
                asset = '\.zip$'
                "#,
            ),
        ]
    }

    fn mm() -> Game {
        Game {
            platform: "n64".into(),
            title: "Legend of Zelda, The: Majora's Mask".into(),
            sha1: None,
        }
    }

    fn ids(opts: &[PlayOption]) -> Vec<&str> {
        opts.iter().map(|o| o.id.as_str()).collect()
    }

    #[test]
    fn lists_recomps_and_emulators_for_the_game() {
        let mut game = mm();
        game.title = "the legend of zelda majoras mask".into();
        let opts = for_game(&game, &catalog(), &HashMap::new(), &Mine::default(), &Settings::default(), "windows-x86_64");
        let mut got = ids(&opts);
        got.sort();
        assert_eq!(got, ["mm-recomp", "n64-emu"]);
    }

    #[test]
    fn higher_score_wins_by_default() {
        let scores = HashMap::from([
            ("mm-recomp".to_string(), Score { average: 4.8, votes: 200 }),
            ("n64-emu".to_string(), Score { average: 3.9, votes: 500 }),
        ]);
        let mut game = mm();
        game.title = "The Legend of Zelda: Majora's Mask".into();
        let opts = for_game(&game, &catalog(), &scores, &Mine::default(), &Settings::default(), "windows-x86_64");
        assert_eq!(ids(&opts), ["mm-recomp", "n64-emu"]);
        assert!(opts[0].recommended);
    }

    #[test]
    fn preferred_kind_beats_score() {
        let scores = HashMap::from([("mm-recomp".to_string(), Score { average: 5.0, votes: 900 })]);
        let settings = Settings { preferred_kind: PreferredKind::Emulators, ..Default::default() };
        let mut game = mm();
        game.title = "The Legend of Zelda: Majora's Mask".into();
        let opts = for_game(&game, &catalog(), &scores, &Mine::default(), &settings, "windows-x86_64");
        assert_eq!(ids(&opts), ["n64-emu", "mm-recomp"]);
    }

    #[test]
    fn own_picks_beat_community_scores() {
        let scores = HashMap::from([("mm-recomp".to_string(), Score { average: 5.0, votes: 900 })]);
        let mut game = mm();
        game.title = "The Legend of Zelda: Majora's Mask".into();
        let fav = Mine { favourites: HashSet::from(["n64-emu".to_string()]), ..Default::default() };
        let opts = for_game(&game, &catalog(), &scores, &fav, &Settings::default(), "windows-x86_64");
        assert_eq!(ids(&opts), ["n64-emu", "mm-recomp"]);
        assert!(opts[0].favourite);

        let liked = Mine { votes: HashMap::from([("n64-emu".to_string(), Vote::Up)]), ..Default::default() };
        let opts = for_game(&game, &catalog(), &scores, &liked, &Settings::default(), "windows-x86_64");
        assert_eq!(ids(&opts), ["n64-emu", "mm-recomp"]);
        assert_eq!(opts[0].my_vote, Vote::Up);

        // A 👎 sinks an option even when it is a favourite.
        let disliked = Mine {
            favourites: HashSet::from(["mm-recomp".to_string()]),
            votes: HashMap::from([("mm-recomp".to_string(), Vote::Down)]),
        };
        let opts = for_game(&game, &catalog(), &scores, &disliked, &Settings::default(), "windows-x86_64");
        assert_eq!(ids(&opts), ["n64-emu", "mm-recomp"]);
    }

    #[test]
    fn recomphaven_tier_breaks_ties_between_unrated_options() {
        let mut cat = catalog();
        let mut game = mm();
        game.title = "the legend of zelda majoras mask".into();
        // Alphabetically "MM Recomp" sorts before "N64 Emu"; a rough tier puts it after.
        cat[0].tier = Some(Tier::C);
        let opts = for_game(&game, &cat, &HashMap::new(), &Mine::default(), &Settings::default(), "windows-x86_64");
        assert_eq!(ids(&opts), ["n64-emu", "mm-recomp"]);
        cat[0].tier = Some(Tier::A);
        let opts = for_game(&game, &cat, &HashMap::new(), &Mine::default(), &Settings::default(), "windows-x86_64");
        assert_eq!(ids(&opts), ["mm-recomp", "n64-emu"]);
        // Votes still count first.
        let scores = HashMap::from([("n64-emu".to_string(), Score { average: 4.8, votes: 50 })]);
        let opts = for_game(&game, &cat, &scores, &Mine::default(), &Settings::default(), "windows-x86_64");
        assert_eq!(ids(&opts), ["n64-emu", "mm-recomp"]);
    }

    #[test]
    fn missing_build_for_platform_is_skipped() {
        let opts = for_game(&mm(), &catalog(), &HashMap::new(), &Mine::default(), &Settings::default(), "android");
        assert!(opts.is_empty());
    }
}
