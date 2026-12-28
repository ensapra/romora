//! One entry per project, however many Addons list it. Entries are matched only by
//! repository identity (forge host + `owner/repo`, case-blind, following known renames),
//! never by name, so forks and platform variants in other repositories stay apart. The
//! player's chosen source (else the one Romora can do most with) gives the builds and
//! releases; integration instructions the chosen source lacks (setup, BIOS, saves, a launch
//! profile, pictures) are taken from the others. Every source is kept, so the player can
//! switch.
//!
//! Profiles-only Addons (`lists == false`) and `setup_only` entries never make a project
//! appear: they only fill in what the listing sources leave out, down to a build's launch
//! details, and firmware lists tell BIOS checks which dumps are good.

use std::collections::{BTreeMap, HashMap};

use crate::catalog::{Build, GameRef, Kind, Manifest, SourceRef, Support};

use super::Firmware;

/// One enabled Addon's entries, in the player's Addon order.
pub struct Listed<'a> {
    pub addon: &'a str,
    pub name: &'a str,
    pub entries: &'a [Manifest],
    /// Its entries show up on their own (a catalog), rather than only adding to others'.
    pub lists: bool,
    pub firmware: &'a Firmware,
}

/// Merges every Addon's entries. `choices` is the player's source per project id.
#[cfg(test)]
pub fn merge(listed: &[Listed], choices: &BTreeMap<String, String>, platform: &str) -> Vec<Manifest> {
    merge_ranked(listed, &|i, _| i, choices, platform)
}

/// Like [`merge`], with the player's order per kind: `rank(i, kind)` is where `listed[i]`
/// stands among the Addons giving that kind (Settings › Store), earlier preferred.
pub fn merge_ranked(listed: &[Listed], rank: &dyn Fn(usize, Kind) -> usize, choices: &BTreeMap<String, String>, platform: &str) -> Vec<Manifest> {
    // Old repository names point at the current one.
    let mut renamed: HashMap<String, String> = HashMap::new();
    for l in listed {
        for e in l.entries {
            for old in e.source.old_keys() {
                renamed.insert(old, e.source.key());
            }
        }
    }
    // An app published only on a web page or an app store is known by its Android app id;
    // when another Addon gives the same app's repository, that is the project.
    let mut by_package: HashMap<String, String> = HashMap::new();
    for l in listed {
        for e in l.entries {
            if let (false, Some(p)) = (e.source.repo.is_empty(), e.app_package()) {
                by_package.entry(format!("android/{}", p.to_ascii_lowercase())).or_insert_with(|| e.source.key());
            }
        }
    }
    let canonical = |key: String| -> String {
        let mut k = by_package.get(&key).cloned().unwrap_or(key);
        for _ in 0..8 {
            match renamed.get(&k) {
                Some(next) if *next != k => k = next.clone(),
                _ => break,
            }
        }
        k
    };

    // A list may file a project under the wrong kind (a pack of native game ports listed among
    // emulators). When setup data describes the project as exactly one kind, and the list
    // names it only as another, the setup's kind wins.
    let mut setup_kinds: HashMap<String, Vec<Kind>> = HashMap::new();
    let mut listed_kinds: HashMap<String, Vec<Kind>> = HashMap::new();
    for l in listed {
        for e in l.entries {
            let by = if e.setup_only || !l.lists { &mut setup_kinds } else { &mut listed_kinds };
            let kinds = by.entry(canonical(e.key())).or_default();
            if !kinds.contains(&e.kind) {
                kinds.push(e.kind);
            }
        }
    }
    setup_kinds.retain(|project, kinds| kinds.len() == 1 && !listed_kinds.get(project).is_some_and(|l| l.contains(&kinds[0])));

    // Group by (project, kind), keeping first-seen order; one Addon's several entries for the
    // same project (one per game of a pack) become one.
    let mut order: Vec<(String, Kind)> = Vec::new();
    let mut groups: HashMap<(String, Kind), Vec<(usize, Manifest)>> = HashMap::new();
    for (rank, l) in listed.iter().enumerate() {
        for e in l.entries {
            let project = canonical(e.key());
            let relabeled;
            let e = match setup_kinds.get(&project) {
                Some(kinds) if kinds[0] != e.kind => {
                    relabeled = Manifest { kind: kinds[0], ..e.clone() };
                    &relabeled
                }
                _ => e,
            };
            let key = (project, e.kind);
            let group = groups.entry(key.clone()).or_insert_with(|| {
                order.push(key.clone());
                Vec::new()
            });
            // (An Addon's own setup for a project it also lists stays apart, to fill in later.)
            match group.iter_mut().find(|(r, m)| *r == rank && m.setup_only == e.setup_only) {
                Some((_, same)) => absorb_games(same, e),
                None => group.push((rank, e.clone())),
            }
        }
    }
    // A project shows up only when an Addon that lists things has it, as more than setup.
    let listing = |rank: &usize, m: &Manifest| listed.get(*rank).is_some_and(|l| l.lists) && !m.setup_only;
    order.retain(|key| groups.get(key).is_some_and(|g| g.iter().any(|(rank, m)| listing(rank, m))));
    let kinds_of = |key: &str| order.iter().filter(|(k, _)| k == key).count();
    let firmware = firmware_by_console(listed);

    order
        .iter()
        .map(|key| {
            let group = groups.remove(key).unwrap_or_default();
            let (sources, profiles): (Vec<_>, Vec<_>) = group.into_iter().partition(|(rank, m)| listing(rank, m));
            // An app known only by its Android app id (read off a web page, or from an app
            // store) still belongs to the project's repository when another Addon names it.
            let repo = sources.iter().chain(&profiles).map(|(_, m)| m).find(|m| !m.source.repo.is_empty()).map(|m| (m.id.clone(), m.source.clone()));
            let mut merged = merge_group(&key.0, sources, listed, &|i| rank(i, key.1), choices, platform);
            for (_, p) in &profiles {
                fill_gaps(&mut merged, p);
                fill_builds(&mut merged, p);
            }
            if let (true, Some((id, source))) = (merged.source.repo.is_empty(), repo) {
                merged.id = id;
                merged.source = crate::catalog::Source { page: merged.source.page.take(), ..source };
            }
            for b in &mut merged.bios {
                if b.known.is_empty() {
                    b.known = firmware.get(&b.system).cloned().unwrap_or_default();
                }
            }
            // The same repository listed as a port by one Addon and an emulator by another
            // stays two entries; the second gets its kind in its id.
            if kinds_of(&key.0) > 1 && order.iter().position(|k| k.0 == key.0) != order.iter().position(|k| k == key) {
                merged.id = format!("{}--{}", merged.id, if merged.kind == Kind::Port { "port" } else { "emulator" });
            }
            merged
        })
        // An emulator list may not say which consoles it runs; when no Addon says, it can't be offered for any game.
        .filter(|m| m.kind != Kind::Emulator || !m.systems.is_empty())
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
        _ => a.platform == b.platform && crate::titles::same(&a.title, &b.title),
    }
}

fn merge_group(key: &str, group: Vec<(usize, Manifest)>, listed: &[Listed], rank: &dyn Fn(usize) -> usize, choices: &BTreeMap<String, String>, platform: &str) -> Manifest {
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
        picked(b).cmp(&picked(a)).then(sb.score().cmp(&sa.score())).then(rank(*ra).cmp(&rank(*rb)))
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

/// Every Addon's firmware lists, one per console; an earlier Addon's entry for a file name wins.
fn firmware_by_console(listed: &[Listed]) -> Firmware {
    let mut out = Firmware::new();
    for l in listed {
        for (console, files) in l.firmware {
            let have = out.entry(console.clone()).or_default();
            for f in files {
                if !have.iter().any(|h| h.name.eq_ignore_ascii_case(&f.name)) {
                    have.push(f.clone());
                }
            }
        }
    }
    out
}

/// Launch details a profile has for a platform the project's builds leave out (how to start
/// it, window options, Android intent), filled into that platform's build. A profile never
/// adds a build: what to download comes only from the listing sources.
fn fill_builds(into: &mut Manifest, profile: &Manifest) {
    for b in &mut into.builds {
        let Some(p) = profile.builds.iter().find(|p| p.platform == b.platform) else { continue };
        fill_build(b, p);
    }
}

fn fill_build(b: &mut Build, p: &Build) {
    if b.executable.is_none() {
        b.executable = p.executable.clone();
    }
    if b.args.is_none() {
        b.args = p.args.clone();
    }
    if b.window.all().next().is_none() {
        b.window = p.window.clone();
    }
    b.rom_beside_executable |= p.rom_beside_executable;
    b.detaches |= p.detaches;
    match (&mut b.android, &p.android) {
        (None, Some(a)) => b.android = Some(a.clone()),
        // A source that names only the app takes the whole intent from the profile.
        (Some(mine), Some(theirs)) if mine.activity.is_none() && mine.action.is_none() && mine.data.is_none() && mine.extras.is_empty() => {
            *mine = crate::catalog::AndroidLaunch { package: std::mem::take(&mut mine.package), ..theirs.clone() };
        }
        (Some(mine), Some(theirs)) => {
            if mine.activity.is_none() {
                mine.activity = theirs.activity.clone();
            }
            for (k, v) in &theirs.cores {
                mine.cores.entry(k.clone()).or_insert_with(|| v.clone());
            }
            if mine.config.is_none() {
                mine.config = theirs.config.clone();
            }
        }
        _ => {}
    }
}

/// What the chosen source leaves out, taken from another source of the same project.
fn fill_gaps(into: &mut Manifest, other: &Manifest) {
    macro_rules! take {
        ($($f:ident),*) => { $( if into.$f.is_none() { into.$f = other.$f.clone(); } )* };
    }
    take!(method, requires, description, tier, homepage, added, license, profile, setup, saves_note, save_shape, updated, popularity, rating, ai, ended, reports);
    macro_rules! take_art {
        ($($f:ident),*) => { $( if into.art.$f.is_none() { into.art.$f = other.art.$f.clone(); } )* };
    }
    take_art!(icon, cover, hero, logo);
    // Screenshots add up across sources, each once.
    for u in &other.art.screenshots {
        if !into.art.screenshots.contains(u) {
            into.art.screenshots.push(u.clone());
        }
    }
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
                if x.igdb.is_none() {
                    x.igdb = g.igdb;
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
    // What another source knows about the same platform's APK: which devices it runs on and
    // who signs it (the project's signing key is the same whichever source lists it).
    for b in &mut into.builds {
        let Some(o) = other.builds.iter().find(|o| o.platform == b.platform) else { continue };
        if b.abis.is_empty() {
            b.abis = o.abis.clone();
        }
        if b.min_sdk.is_none() {
            b.min_sdk = o.min_sdk;
        }
        if b.signer.is_none() {
            b.signer = o.signer.clone();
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
        let none = Firmware::new();
        merge(&[Listed { addon: "a", name: "A", entries: &a, lists: true, firmware: &none }, Listed { addon: "b", name: "B", entries: &b, lists: true, firmware: &none }], &choices, "windows-x86_64")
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
    fn the_order_for_the_entrys_kind_breaks_ties() {
        let a = vec![port("a", "zelda", "Zelda64Recomp/Zelda64Recomp", "Majora's Mask", json!({}))];
        let b = vec![port("b", "zelda", "Zelda64Recomp/Zelda64Recomp", "Majora's Mask", json!({}))];
        let none = Firmware::new();
        let listed = [Listed { addon: "a", name: "A", entries: &a, lists: true, firmware: &none }, Listed { addon: "b", name: "B", entries: &b, lists: true, firmware: &none }];
        // Equal support: listing order wins, unless the ports order puts B first.
        assert_eq!(merge(&listed, &BTreeMap::new(), "windows-x86_64")[0].addon, "a");
        let b_first = |i: usize, k: Kind| if k == Kind::Port { 1 - i } else { i };
        let out = merge_ranked(&listed, &b_first, &BTreeMap::new(), "windows-x86_64");
        assert_eq!(out[0].addon, "b");
        assert_eq!(out[0].sources.iter().map(|s| s.addon.as_str()).collect::<Vec<_>>(), ["b", "a"]);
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

    #[test]
    fn setup_corrects_a_kind_the_list_got_wrong() {
        let mut list = vec![entry(json!({ "id": "dev.pack", "name": "Pack", "kind": "emulator", "source": { "repo": "o/pack" },
            "builds": [{ "platform": "android", "glob": "*.apk", "android": { "package": "dev.pack" } }] }))];
        list[0].addon = "list".into();
        let setup = vec![port("setup", "pack", "O/Pack", "Game", json!({ "setup_only": true, "description": "Native ports",
            "builds": [{ "platform": "android", "android": { "package": "dev.pack", "activity": "dev.pack.Launch" } }] }))];
        let none = Firmware::new();
        let out = merge(&[Listed { addon: "setup", name: "S", entries: &setup, lists: true, firmware: &none },
                          Listed { addon: "list", name: "L", entries: &list, lists: true, firmware: &none }], &BTreeMap::new(), "android");
        assert_eq!(out.len(), 1, "an emulator with no consoles would be dropped; as a port it shows");
        let m = &out[0];
        assert_eq!(m.kind, Kind::Port);
        assert_eq!(m.addon, "list");
        assert_eq!(m.games[0].title, "Game");
        assert_eq!(m.description.as_deref(), Some("Native ports"));
        assert_eq!(m.builds[0].android.as_ref().unwrap().activity.as_deref(), Some("dev.pack.Launch"));
        // A repository the lists name as both kinds is left alone.
        let mut both = list.clone();
        both.push(port("list", "pack-port", "o/pack", "Game", json!({})));
        let out = merge(&[Listed { addon: "setup", name: "S", entries: &setup, lists: true, firmware: &none },
                          Listed { addon: "list", name: "L", entries: &both, lists: true, firmware: &none }], &BTreeMap::new(), "android");
        assert_eq!(out.len(), 1, "the emulator without consoles still drops out");
        assert_eq!(out[0].kind, Kind::Port);
    }

    #[test]
    fn profiles_only_fill_in_and_never_list() {
        let mut listing = vec![entry(json!({ "id": "duck", "name": "DuckStation", "kind": "emulator", "systems": ["psx"], "source": { "repo": "stenzek/duckstation" },
            "builds": [{ "platform": "windows-x86_64", "glob": "*.zip" }, { "platform": "android", "glob": "*.apk" }] }))];
        let profiles = vec![
            entry(json!({ "id": "duckstation", "name": "DuckStation", "kind": "emulator", "systems": ["psx"], "source": { "repo": "Stenzek/DuckStation" },
                "bios": [{ "system": "psx", "name": "a PlayStation BIOS", "files": ["*.bin"] }],
                "builds": [{ "platform": "windows-x86_64", "args": ["-batch", "{rom}"], "window": { "fullscreen": ["-fullscreen"] } },
                           { "platform": "android", "android": { "package": "com.github.stenzek.duckstation", "activity": ".EmulationActivity" } },
                           { "platform": "linux-x86_64", "args": ["{rom}"] }] })),
            entry(json!({ "id": "only-here", "name": "Only here", "kind": "emulator", "systems": ["psx"], "source": { "repo": "o/only-here" } })),
        ];
        listing[0].addon = "quiver".into();
        let none = Firmware::new();
        let firmware = Firmware::from([("psx".to_string(), vec![crate::catalog::KnownFile { name: "scph5501.bin".into(), size: 524288, md5: Some("490f666e1afb15b7362b406ed1cea246".into()) }])]);
        let out = merge(
            &[Listed { addon: "setup", name: "P", entries: &profiles, lists: false, firmware: &firmware },
              Listed { addon: "quiver", name: "Q", entries: &listing, lists: true, firmware: &none }],
            &BTreeMap::new(), "windows-x86_64");
        assert_eq!(out.len(), 1, "a profile alone lists nothing");
        let m = &out[0];
        assert_eq!(m.addon, "quiver");
        assert_eq!(m.sources.len(), 1, "a profile is not a source to install from");
        let win = m.builds.iter().find(|b| b.platform == "windows-x86_64").unwrap();
        assert_eq!(win.args.as_deref(), Some(&["-batch".to_string(), "{rom}".to_string()][..]));
        assert!(win.window.fullscreen.is_some());
        let android = m.builds.iter().find(|b| b.platform == "android").unwrap();
        assert_eq!(android.android.as_ref().unwrap().package, "com.github.stenzek.duckstation");
        assert!(!m.builds.iter().any(|b| b.platform == "linux-x86_64"), "a profile adds no downloads");
        assert_eq!(m.bios[0].known[0].name, "scph5501.bin");
    }
}
