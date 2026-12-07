// Obtainium Emulation Pack (https://github.com/RJNY/Obtainium-Emulation-Pack, public domain):
// Obtainium's list of Android emulator apps, each with its source, package name and the
// pattern that picks its APK. Romora lists the emulators whose source is a GitHub repository
// (it reads their releases there); apps found on web pages, frontends, PC emulation and
// track-only items are left out, as are nightly twins of an app already listed.

fn catalog(r, ctx) {
    let out = [];
    let seen = #{};
    for a in r.pack.apps {
        let cats = if type_of(a.categories) == "array" { a.categories } else { [] };
        if !("Emulator" in cats) { continue; }
        let repo = github_repo(if type_of(a.url) == "string" { a.url } else { "" });
        if repo == "" { continue; }
        let key = repo.to_lower();
        if key in seen { continue; }
        // Track-only items carry a number, not a package name.
        if type_of(a.id) != "string" || !a.id.contains(".") { continue; }
        let s = #{};
        if type_of(a.additionalSettings) == "string" { s = parse_json(a.additionalSettings); }
        if type_of(s) != "map" { s = #{}; }
        if s.includePrereleases == true && a.name.to_lower().contains("nightly") { continue; }
        let build = #{ platform: "android", android: #{ "package": a.id } };
        let filter = if type_of(s.apkFilterRegEx) == "string" { s.apkFilterRegEx } else { "" };
        if filter != "" && s.invertAPKFilter != true {
            build.asset = if filter.contains("apk") { filter } else { "(?i)(" + filter + ").*\\.apk$" };
        } else {
            build.glob = "*.apk";
        }
        seen[key] = true;
        let e = #{
            id: a.id,
            name: a.name,
            kind: "emulator",
            source: #{ repo: repo },
            homepage: a.url,
            builds: [build],
        };
        if type_of(s.about) == "string" && s.about != "" { e.description = s.about; }
        out.push(e);
    }
    out
}
