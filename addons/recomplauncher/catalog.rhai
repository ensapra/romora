// RecompLauncher (https://recomplauncher.com): the list its launcher reads, pc-catalog.json.
// That list is the launcher's own data, not a documented interface, so this script reads it
// defensively: anything it doesn't understand is left out, never guessed. What RecompLauncher
// documents is recomplauncher.json in each release (inputs, prepare, start, settings, games),
// which Romora reads from the release itself; the list's `launcher` copy is used only for
// releases that don't carry one.

fn platform_of(os) {
    switch os {
        "windows" => "windows-x86_64",
        "linux" => "linux-x86_64",
        "macos" => "macos",
        "android" => "android",
        _ => ""
    }
}

fn start_for(boot, os) {
    if boot == () || boot.start_is == "launcher" { return (); }
    switch os {
        "windows" => boot.start,
        "linux" => boot.start_linux,
        "macos" => boot.start_macos,
        _ => ()
    }
}

// The pictures in an app's `media` list (its screenshots): plain addresses, or items with a
// `url` (or `src`), leaving out videos.
fn media_pictures(media) {
    let out = [];
    if type_of(media) != "array" { return out; }
    for m in media {
        let url = if type_of(m) == "string" { m } else if type_of(m) == "map" { if type_of(m.url) == "string" { m.url } else if type_of(m.src) == "string" { m.src } else { "" } } else { "" };
        let kind = if type_of(m) == "map" && type_of(m["type"]) == "string" { m["type"].to_lower() } else { "" };
        let lower = url.to_lower();
        if !url.starts_with("https://") || kind == "video" || lower.contains("youtube.") || lower.contains("youtu.be") || lower.ends_with(".mp4") || lower.ends_with(".webm") { continue; }
        if !out.contains(url) { out.push(url); }
    }
    out
}

// Every app the list has. Besides `apps`, the list keeps apps that only newer RecompLauncher
// versions show in `apps_min` groups (e.g. Forgejo-hosted projects, Android apps), which
// Romora reads just the same. An id is taken once.
fn all_apps(list) {
    let out = [];
    let seen = #{};
    let groups = [list.apps];
    if type_of(list.apps_min) == "array" {
        for g in list.apps_min {
            if type_of(g) == "map" && type_of(g.apps) == "array" { groups.push(g.apps); }
        }
    }
    for g in groups {
        if type_of(g) != "array" { continue; }
        for a in g {
            if type_of(a) != "map" || type_of(a.id) != "string" || seen.contains(a.id) { continue; }
            seen[a.id] = true;
            out.push(a);
        }
    }
    out
}

// Where the project lives. Forgejo projects come as `host/owner/repo`.
fn source_of(a) {
    if a.host == "gitlab" { return #{ repo: a.repo, gitlab: true }; }
    if a.host == "forgejo" {
        let p = a.repo.split("/");
        if p.len() != 3 || !p[0].contains(".") { return (); }
        return #{ repo: p[1] + "/" + p[2], forge: p[0] };
    }
    #{ repo: a.repo }
}

fn catalog(r, ctx) {
    let out = [];
    for a in all_apps(r.list) {
        if a.soon == true || type_of(a.repo) != "string" || a.repo == "" { continue; }
        let source = source_of(a);
        if source == () { continue; }
        let e = #{
            id: a.id,
            name: a.name,
            kind: "port",
            description: if a.blurb != () && a.blurb != "" { a.blurb } else { a.description },
            requires: a.needs,
            source: source,
            homepage: "https://recomplauncher.com/game/" + a.id,
            license: a.license,
            popularity: a.players,
            builds: [],
            pins: #{},
            art: #{},
            games: [],
        };
        if a.added != () { e.added = a.added.sub_string(0, 10); }
        for k in ["icon", "cover", "hero", "logo"] {
            let v = a[k];
            if type_of(v) == "string" && v.starts_with("https://") { e.art[k] = v; }
        }
        let shots = media_pictures(a.media);
        if shots.len() > 0 { e.art.screenshots = shots; }
        let origin = if a.origin == () { "" } else { a.origin };
        let profile_games = if type_of(a.launcher) == "map" && type_of(a.launcher.games) == "array" { a.launcher.games } else { [] };
        if profile_games.len() > 0 {
            // A pack: one install with several games, each started by its id in the profile.
            for g in profile_games {
                let x = #{ id: g.id, title: g.name, platform: origin };
                if a.games != () {
                    for listed in a.games {
                        if listed.name == g.name && type_of(listed.cover) == "string" && listed.cover.starts_with("https://") { x.cover = listed.cover; }
                    }
                }
                e.games.push(x);
            }
        } else if a.games != () && a.games.len() > 0 {
            for g in a.games {
                let x = #{ title: g.name, platform: origin };
                if type_of(g.cover) == "string" && g.cover.starts_with("https://") { x.cover = g.cover; }
                e.games.push(x);
            }
        } else {
            e.games.push(#{ title: a.game, platform: origin });
        }
        // Both are maps by OS; the list sends an empty array when there are none.
        let boot = if type_of(a.boot) == "map" { a.boot } else { () };
        let assets = if type_of(a.assets) == "map" { a.assets } else { #{} };
        for os in assets.keys() {
            let p = platform_of(os);
            let glob = assets[os];
            if p == "" || type_of(glob) != "string" || glob == "" { continue; }
            let b = #{ platform: p, glob: glob };
            let start = start_for(boot, os);
            if type_of(start) == "string" && start != "" { b.executable = start; }
            if os == "android" {
                if a.android_package != () { b.android = #{ "package": a.android_package }; }
                // Which devices the APK runs on, and the developer's signing certificate.
                if type_of(a.android_abis) == "array" {
                    let abis = [];
                    for x in a.android_abis { if type_of(x) == "string" { abis.push(x); } }
                    if abis.len() > 0 { b.abis = abis; }
                }
                if type_of(a.android_min_sdk) == "i64" && a.android_min_sdk > 0 { b.min_sdk = a.android_min_sdk; }
                if type_of(a.android_sig) == "string" && a.android_sig.len() == 64 { b.signer = a.android_sig.to_lower(); }
            }
            e.builds.push(b);
        }
        if type_of(a.files) == "map" {
            for os in a.files.keys() {
                let f = a.files[os];
                if f != () && f.name != () && type_of(f.sha256) == "string" && f.sha256.len() == 64 { e.pins[f.name] = f.sha256; }
            }
        }
        if type_of(a.launcher) == "map" { e.profile = a.launcher; }
        // The game's IGDB id finds the player's copy whatever its title (one-game entries only).
        if e.games.len() == 1 && type_of(a.about) == "map" && type_of(a.about.igdb) == "i64" && a.about.igdb > 0 {
            e.games[0].igdb = a.about.igdb;
        }
        // Projects that won't get updates any more.
        if a.status == "ended" {
            e.ended = if type_of(a.status_note) == "string" && a.status_note != "" { a.status_note } else { "Its developer stopped working on it." };
        } else if a.archived == true {
            e.ended = "Its repository is archived.";
        }
        // Android: where the app keeps its saves in shared storage, which Romora reads with
        // "All files access". Several paths are alternatives: the first is used.
        if type_of(a.android_saves) == "array" && a.android_saves.len() > 0 && type_of(a.android_saves[0]) == "string" && a.android_saves[0].starts_with("{storage}/") {
            e.saves = [#{ platform: "android", path: a.android_saves[0], matching: "tree" }];
        }
        let kind = if boot == () || type_of(boot.kind) != "string" { "" } else { boot.kind };
        if a.setup_required == true || kind == "installer" {
            e.unsupported = "It installs with its own setup program, which Romora doesn't run.";
            if a.setup_steps != () { e.manual_steps = a.setup_steps; }
        } else if kind == "source" {
            e.unsupported = "It is built from source on your computer.";
        } else if kind == "not-a-game" {
            continue;
        }
        out.push(e);
    }
    out
}
