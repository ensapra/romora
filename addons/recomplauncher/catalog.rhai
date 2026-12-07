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

fn catalog(r, ctx) {
    let out = [];
    for a in r.list.apps {
        if a.soon == true || a.repo == () || a.repo == "" { continue; }
        let source = #{ repo: a.repo };
        if a.host == "gitlab" { source.gitlab = true; }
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
            if os == "android" && a.android_package != () { b.android = #{ "package": a.android_package }; }
            e.builds.push(b);
        }
        if type_of(a.files) == "map" {
            for os in a.files.keys() {
                let f = a.files[os];
                if f != () && f.name != () && type_of(f.sha256) == "string" && f.sha256.len() == 64 { e.pins[f.name] = f.sha256; }
            }
        }
        if type_of(a.launcher) == "map" { e.profile = a.launcher; }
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
