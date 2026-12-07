// Quiver (https://quiverlauncher.com): its public, read-only API v1 (openapi.json, 1.3.0).
// `ports` and `emulators` are /apps pages, `status` is /release-status, which is where each
// app's repository is. Apps without a repository Romora can read releases from are left out.

fn platform_of(os) {
    switch os {
        "windows" => "windows-x86_64",
        "linux" => "linux-x86_64",
        "macos" => "macos",
        "android" => "android",
        _ => ""
    }
}

// A count as a whole number: the API sends ints or floats, or nothing.
fn whole(n) {
    switch type_of(n) { "i64" => n, "f64" => n.to_int(), _ => 0 }
}

fn catalog(r, ctx) {
    let repos = #{};
    for s in r.status {
        if s.repository != () && s.slug != () {
            repos[s.slug] = #{ repo: s.repository, provider: s.provider };
        }
    }
    let out = [];
    for a in r.ports + r.emulators {
        let found = repos[a.slug];
        if found == () { continue; }
        let source = #{ repo: found.repo };
        if found.provider == "gitlab" { source.gitlab = true; }
        else if found.provider != "github" && found.provider != () {
            // Gitea and Forgejo servers: the host is in the app's own links, not here.
            continue;
        }
        let e = #{
            id: a.slug,
            name: if a.projectType == "port" && a.projectName != () { a.projectName } else { a.name },
            kind: if a.projectType == "port" { "port" } else { "emulator" },
            description: a.description,
            source: source,
            homepage: "https://quiverlauncher.com/apps/" + a.slug,
            builds: [],
            art: #{},
        };
        if a.addedAt != () { e.added = iso_date(a.addedAt); }
        if a.lastReleaseAt != () { e.updated = a.lastReleaseAt / 1000; }
        if a.reviewCount != () && a.reviewCount > 0 {
            e.rating = #{ score: 5.0 * a.recommended.to_float() / a.reviewCount.to_float(), count: a.reviewCount };
        }
        if a.artwork != () { e.art.icon = a.artwork; }
        // How much of it was made with AI, as its listing says.
        if a.aiLevel == "generated" || a.aiLevel == "assisted" { e.ai = a.aiLevel; }
        // Players' reports: how many say it doesn't work, how many hit problems.
        let broken = whole(a.reportBroken);
        let issues = whole(a.reportIssues);
        if broken > 0 || issues > 0 { e.reports = #{ broken: broken, issues: issues }; }
        let lib = a.libraryArt;
        if lib != () {
            if lib.capsule != () { e.art.cover = lib.capsule; }
            if lib.hero != () { e.art.hero = lib.hero; }
            if lib.logo != () { e.art.logo = lib.logo; }
        }
        let consoles = if a.consoles == () { [] } else { a.consoles };
        if a.projectType == "port" {
            let console = if a.basedOn != () && a.basedOn.console != () { a.basedOn.console } else if consoles.len() > 0 { consoles[0] } else { "" };
            if console == "" { continue; }
            e.method = if a.tags != () && a.tags.contains("decomp") { "decomp" } else { "recomp" };
            e.games = [];
            for g in a.games { e.games.push(#{ id: g.slug, title: g.title, platform: console }); }
            if e.games.len() == 0 { e.games.push(#{ title: a.name, platform: console }); }
        } else {
            e.systems = consoles;
            if consoles.len() == 0 { continue; }
        }
        let exes = if a.launcher != () { a.launcher.preferredExecutables } else { () };
        for os in a.supportedOS {
            let p = platform_of(os);
            if p == "" { continue; }
            let b = #{ platform: p };
            if exes != () && exes[os] != () && exes[os].len() > 0 { b.executable = exes[os][0]; }
            e.builds.push(b);
        }
        out.push(e);
    }
    out
}
