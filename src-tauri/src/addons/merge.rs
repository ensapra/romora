//! One entry per project, however many Addons list it. Entries are matched only by
//! repository identity (forge host + `owner/repo`, case-blind, following known renames),
//! never by name, so forks and platform variants in other repositories stay apart. The
//! player's chosen source (else the one Romora can do most with) gives the builds and
//! releases; integration instructions the chosen source lacks (setup, BIOS, saves, a launch
//! profile, pictures) are taken from the others. Every source is kept, so the player can
//! switch.

use std::collections::{BTreeMap, HashMap};

use crate::catalog::{GameRef, Kind, Launch, Manifest, SourceRef, Support};

/// One enabled Addon's entries, in the player's Addon order.
pub struct Listed<'a> {
    pub addon: &'a str,
    pub name: &'a str,
    pub entries: &'a [Manifest],
}

/// Merges every Addon's entries. `choices` is the player's source per project id.
pub fn merge(listed: &[Listed], choices: &BTreeMap<String, String>, platform: &str) -> Vec<Manifest> {
    // Old repository names point at the current one.
    let mut renamed: HashMap<String, String> = HashMap::new();
    for l in listed {
        for e in l.entries {
            for old in e.source.old_keys() {
                renamed.insert(old, e.source.key());
            }
        }
    }
    let canonical = |key: String| -> String {
        let mut k = key;
        for _ in 0..8 {
            match renamed.get(&k) {
                Some(next) if *next != k => k = next.clone(),
                _ => break,
            }
        }
        k
    };

    // Group by (project, kind), keeping first-seen order; one Addon's several entries for the
    // same project (one per game of a pack) become one.
    let mut order: Vec<(String, Kind)> = Vec::new();
    let mut groups: HashMap<(String, Kind), Vec<(usize, Manifest)>> = HashMap::new();
    for (rank, l) in listed.iter().enumerate() {
        for e in l.entries {
            let key = (canonical(e.source.key()), e.kind);
            let group = groups.entry(key.clone()).or_insert_with(|| {
                order.push(key.clone());
                Vec::new()
            });
            match group.iter_mut().find(|(r, _)| *r == rank) {
                Some((_, same)) => absorb_games(same, e),
                None => group.push((rank, e.clone())),
            }
        }
    }
    let kinds_of = |key: &str| order.iter().filter(|(k, _)| k == key).count();

    order
        .iter()
        .map(|key| {
            let group = groups.remove(key).unwrap_or_default();
            let mut merged = merge_group(&key.0, group, listed, choices, platform);
            // The same repository listed as a port by one Addon and an emulator by another
            // stays two entries; the second gets its kind in its id.
            if kinds_of(&key.0) > 1 && order.iter().position(|k| k.0 == key.0) != order.iter().position(|k| k == key) {
                merged.id = format!("{}--{}", merged.id, if merged.kind == Kind::Port { "port" } else { "emulator" });
            }
            merged
        })
        .collect()
}

fn absorb_games(into: &mut Manifest, other: &Manifest) {
    for g in &other.games {
        if !into.games.iter().any(|x| same_game(x, g)) {
            into.games.push(g.clone());
        }
    }
    for s in &other.systems {
        if !into.systems.contains(s) {
            into.systems.push(s.clone());
        }
    }
}

fn same_game(a: &GameRef, b: &GameRef) -> bool {
    match (&a.id, &b.id) {
        (Some(x), Some(y)) => x == y,
        _ => a.platform == b.platform && crate::options::same_title(&a.title, &b.title),
    }
}

/// How much Romora can do with a source here: install first, then a direct launch, then
/// setup and saves.
fn score(s: &Support) -> u8 {
    (s.install as u8) * 8 + (s.launch == Launch::Direct) as u8 * 4 + (s.configure as u8) * 2 + s.saves as u8
}

fn merge_group(key: &str, group: Vec<(usize, Manifest)>, listed: &[Listed], choices: &BTreeMap<String, String>, platform: &str) -> Manifest {
    // The id of the repository's current name, even when an Addon still lists the old one.
    let id = group.iter().find(|(_, m)| m.source.key() == key).unwrap_or(&group[0]).1.id.clone();
    let chosen = choices.get(&id);
    let mut ranked: Vec<(usize, Manifest, Support)> = group
        .into_iter()
        .map(|(rank, m)| {
            let s = m.support(platform);
            (rank, m, s)
        })
        .collect();
    ranked.sort_by(|(ra, a, sa), (rb, b, sb)| {
        let picked = |m: &Manifest| chosen.is_some_and(|c| *c == m.addon);
        picked(b).cmp(&picked(a)).then(score(sb).cmp(&score(sa))).then(ra.cmp(rb))
    });

    let mut merged = ranked[0].1.clone();
    for (_, other, _) in ranked.iter().skip(1) {
        fill_gaps(&mut merged, other);
    }
    merged.id = id;
    // Each source's support is judged with the shared integration filled in, as installing
    // from it would get.
    merged.sources = ranked
        .iter()
        .map(|(rank, m, _)| {
            let mut view = merged.clone();
            view.addon = m.addon.clone();
            view.builds = m.builds.clone();
            view.unsupported = m.unsupported.clone();
            view.manual_steps = m.manual_steps.clone();
            view.source.gitlab = m.source.gitlab;
            SourceRef {
                addon: m.addon.clone(),
                addon_name: listed.get(*rank).map(|l| l.name.to_string()).unwrap_or_default(),
                source_id: m.source_id.clone(),
                support: view.support(platform),
                page: m.homepage.clone(),
            }
        })
        .collect();
    merged
}

/// What the chosen source leaves out, taken from another source of the same project.
fn fill_gaps(into: &mut Manifest, other: &Manifest) {
    macro_rules! take {
        ($($f:ident),*) => { $( if into.$f.is_none() { into.$f = other.$f.clone(); } )* };
    }
    take!(method, requires, description, tier, homepage, added, license, profile, setup, saves_note, updated, popularity, rating);
    macro_rules! take_art {
        ($($f:ident),*) => { $( if into.art.$f.is_none() { into.art.$f = other.art.$f.clone(); } )* };
    }
    take_art!(icon, cover, hero, logo);
    if into.bios.is_empty() {
        into.bios = other.bios.clone();
    }
    if into.save_formats.is_empty() {
        into.save_formats = other.save_formats.clone();
    }
    if into.saves.is_empty() {
        into.saves = other.saves.clone();
        into.no_saves |= other.no_saves;
    }
    for a in &other.aliases {
        if !into.aliases.contains(a) {
            into.aliases.push(a.clone());
        }
    }
    for r in &other.source.renamed_from {
        if !into.source.renamed_from.contains(r) {
            into.source.renamed_from.push(r.clone());
        }
    }
    // Pack games one source knows and another doesn't, and ROM hashes for matching.
    for g in &other.games {
        match into.games.iter_mut().find(|x| same_game(x, g)) {
            Some(x) => {
                for h in &g.sha1 {
                    if !x.sha1.contains(h) {
                        x.sha1.push(h.clone());
                    }
                }
                if x.cover.is_none() {
                    x.cover = g.cover.clone();
                }
            }
            None => into.games.push(g.clone()),
        }
    }
    for s in &other.systems {
        if !into.systems.contains(s) {
            into.systems.push(s.clone());
        }
    }
    // Checksums agree or are dropped: a file two sources pinned differently is checked against
    // neither, and the forge's own digest still applies.
    for (name, sha) in &other.pins {
        match into.pins.get(name) {
            Some(mine) if !mine.eq_ignore_ascii_case(sha) => {
                log::warn!("{}: sources disagree on the checksum of {name}; ignoring both", into.name);
                into.pins.remove(name);
            }
            Some(_) => {}
            None => {
                into.pins.insert(name.clone(), sha.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::tests::entry;
    use serde_json::json;

    fn port(addon: &str, sid: &str, repo: &str, title: &str, extra: serde_json::Value) -> Manifest {
        let mut v = json!({ "id": sid, "name": title, "kind": "port", "source": { "repo": repo },
            "games": [{ "platform": "n64", "title": title }],
            "builds": [{ "platform": "windows-x86_64", "glob": "*.zip" }] });
        if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
            o.extend(e.clone());
        }
        let mut m = entry(v);
        m.addon = addon.into();
        m
    }

    fn run(a: Vec<Manifest>, b: Vec<Manifest>, choices: &[(&str, &str)]) -> Vec<Manifest> {
        let choices = choices.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        merge(&[Listed { addon: "a", name: "A", entries: &a }, Listed { addon: "b", name: "B", entries: &b }], &choices, "windows-x86_64")
    }

    #[test]
    fn same_repository_is_one_entry_with_both_sources() {
        let a = vec![port("a", "zelda", "Zelda64Recomp/Zelda64Recomp", "Majora's Mask", json!({}))];
        let b = vec![port("b", "zelda-64", "zelda64recomp/zelda64recomp", "Majora's Mask", json!({ "profile": { "format": 1, "start": { "program": ["z.exe"] } } }))];
        let out = run(a, b, &[]);
        assert_eq!(out.len(), 1);
        let m = &out[0];
        assert_eq!(m.id, "zelda64recomp--zelda64recomp");
        // B launches directly, so it is the default source; A's listing is kept.
        assert_eq!(m.addon, "b");
        assert_eq!(m.sources.iter().map(|s| s.addon.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        assert_eq!(m.sources[0].source_id, "zelda-64");
    }

    #[test]
    fn similar_names_in_other_repositories_stay_apart() {
        let a = vec![port("a", "soh", "HarbourMasters/Shipwright", "Ocarina of Time", json!({}))];
        let b = vec![port("b", "soh-android", "linkzenic/Shipwright-Android", "Ocarina of Time", json!({}))];
        assert_eq!(run(a, b, &[]).len(), 2);
    }

    #[test]
    fn the_players_choice_wins_and_gaps_are_filled() {
        let a = vec![port("a", "x", "o/x", "X", json!({ "art": { "icon": "https://a/i.png" }, "pins": { "x.zip": "aa".repeat(32) } }))];
        let b = vec![port("b", "x", "o/x", "X", json!({ "description": "From B", "pins": { "x.zip": "bb".repeat(32) } }))];
        let out = run(a, b, &[("o--x", "b")]);
        let m = &out[0];
        assert_eq!(m.addon, "b");
        assert_eq!(m.description.as_deref(), Some("From B"));
        assert_eq!(m.art.icon.as_deref(), Some("https://a/i.png"));
        assert!(m.pins.is_empty(), "conflicting checksums are dropped");
    }

    #[test]
    fn renamed_repositories_and_packs() {
        let a = vec![
            port("a", "g1", "o/new", "Game One", json!({ "source": { "repo": "o/new", "renamed_from": ["o/old"] } })),
            port("a", "g2", "o/new", "Game Two", json!({ "source": { "repo": "o/new" } })),
        ];
        let b = vec![port("b", "pack", "O/Old", "Game One", json!({ "games": [{ "id": "g3", "platform": "n64", "title": "Game Three" }] }))];
        let out = run(a, b, &[]);
        assert_eq!(out.len(), 1, "{:?}", out.iter().map(|m| &m.id).collect::<Vec<_>>());
        let titles: Vec<&str> = out[0].games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Game One", "Game Two", "Game Three"]);
        assert_eq!(out[0].id, "o--new");
    }

    #[test]
    fn a_port_and_an_emulator_in_one_repo_stay_two() {
        let a = vec![port("a", "x", "o/x", "X", json!({}))];
        let b = vec![entry(json!({ "id": "x", "name": "X emu", "kind": "emulator", "systems": ["n64"], "source": { "repo": "o/x" } }))];
        let out = run(a, b, &[]);
        assert_eq!(out.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["o--x", "o--x--emulator"]);
    }
}
