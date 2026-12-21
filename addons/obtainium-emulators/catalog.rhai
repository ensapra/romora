// Obtainium Emulation Pack (https://github.com/RJNY/Obtainium-Emulation-Pack, public domain):
// Obtainium's list of Android emulator apps, each with its source, package name and the
// pattern that picks its APK. Romora reads releases from where the pack says: a GitHub
// repository, a Forgejo/Gitea/Codeberg server, or the project's own download page (read the
// same way Obtainium does). The consoles come from the pack's own description ("GameCube and
// Wii emulator"). Frontends, PC emulation, track-only items and nightly twins of an app
// already listed are left out.

// "https://host/owner/repo/..." -> #{ host, repo }, or () for anything shorter.
fn forge_parts(url) {
    if !url.starts_with("https://") { return (); }
    let parts = url.sub_string(8).split("/");
    if parts.len() < 3 || parts[0] == "" || parts[1] == "" || parts[2] == "" { return (); }
    let repo = parts[2];
    if repo.ends_with(".git") { repo = repo.sub_string(0, repo.len() - 4); }
    #{ host: parts[0].to_lower(), repo: parts[1] + "/" + repo }
}

// RomM slugs for the consoles a description names, e.g. "Dreamcast, NAOMI, and Atomiswave emulator".
fn systems_of(about) {
    let text = about;
    let cut = text.index_of("(");
    if cut >= 0 { text = text.sub_string(0, cut); }
    let end = text.to_lower().index_of(" emulator");
    if end < 0 { return []; }
    text = text.sub_string(0, end);
    text.replace(", and ", ",");
    text.replace(" and ", ",");
    let out = [];
    for part in text.split(",") {
        let name = part;
        name.trim();
        let slug = console_slug(name);
        if slug != "" && !(slug in out) { out.push(slug); }
    }
    out
}

fn setting(s, key) {
    if s.contains(key) { s[key] } else { () }
}

fn text_of(v) {
    if type_of(v) == "string" { v } else { "" }
}

// Obtainium's settings for a download page, as Romora's page source.
fn page_of(url, s) {
    let page = #{ url: url, links: text_of(setting(s, "customLinkFilterRegex")) };
    let follow = [];
    let steps = setting(s, "intermediateLink");
    if type_of(steps) == "array" {
        for step in steps {
            if type_of(step) == "map" && text_of(setting(step, "customLinkFilterRegex")) != "" {
                follow.push(step.customLinkFilterRegex);
            }
        }
    }
    if follow.len() > 0 { page.follow = follow; }
    if setting(s, "matchLinksOutsideATags") == true { page.anywhere = true; }
    if setting(s, "skipSort") == true { page.no_sort = true; }
    if setting(s, "reverseSort") == true { page.reverse = true; }
    if setting(s, "sortByLastLinkSegment") == true { page.by_file = true; }
    let version = text_of(setting(s, "versionExtractionRegEx"));
    if version != "" {
        page.version = version;
        let groups = text_of(setting(s, "matchGroupToUse"));
        if groups != "" { page.version_groups = groups; }
        if setting(s, "versionExtractWholePage") == true { page.version_from_page = true; }
    }
    let headers = setting(s, "requestHeader");
    if type_of(headers) == "array" {
        for h in headers {
            let line = if type_of(h) == "map" { text_of(setting(h, "requestHeader")) } else { "" };
            if line.to_lower().starts_with("user-agent:") {
                let ua = line.sub_string(11);
                ua.trim();
                page.user_agent = ua;
            }
        }
    }
    page
}

fn catalog(r, ctx) {
    let out = [];
    let seen = #{};
    // Current upstream stores one app per src/apps/*.json; older cached packs use apps.
    let apps = [];
    if type_of(r.pack.apps) == "array" {
        apps = r.pack.apps;
    } else {
        for path in r.pack.keys() {
            if path.contains("/src/apps/") && path.ends_with(".json") {
                apps.push(r.pack[path]);
            }
        }
    }
    for a in apps {
        let cats = if type_of(a.categories) == "array" { a.categories } else { [] };
        if !("Emulator" in cats) { continue; }
        // Track-only items carry a number, not a package name.
        if type_of(a.id) != "string" || !a.id.contains(".") { continue; }
        let url = text_of(a.url);
        let s = #{};
        if type_of(a.additionalSettings) == "string" { s = parse_json(a.additionalSettings); }
        else if type_of(a.additionalSettings) == "map" { s = a.additionalSettings; }
        if type_of(s) != "map" { s = #{}; }
        if s.includePrereleases == true && a.name.to_lower().contains("nightly") { continue; }
        let kind = text_of(a.overrideSource);

        let source = ();
        let key = "";
        let gh = github_repo(url);
        if gh != "" {
            source = #{ repo: gh };
            key = gh.to_lower();
        } else if kind == "Codeberg" || kind == "Forgejo" || kind == "Gitea" {
            let f = forge_parts(url);
            if f == () { continue; }
            source = #{ repo: f.repo, forge: f.host };
            key = f.host + "/" + f.repo.to_lower();
        } else if kind == "HTML" && url.starts_with("https://") {
            source = #{ repo: "", page: page_of(url, s) };
            key = a.id.to_lower();
        } else {
            continue;
        }
        if key in seen { continue; }

        let build = #{ platform: "android", android: #{ "package": a.id } };
        let filter = text_of(s.apkFilterRegEx);
        if source.contains("page") {
            // The page's own pattern already picks the one file.
            build.glob = "*";
        } else if filter != "" && s.invertAPKFilter != true {
            build.asset = if filter.contains("apk") { filter } else { "(?i)(" + filter + ").*\\.apk$" };
        } else {
            build.glob = "*.apk";
        }
        seen[key] = true;
        let e = #{
            id: a.id,
            name: a.name,
            kind: "emulator",
            source: source,
            homepage: url,
            builds: [build],
        };
        let about = text_of(s.about);
        if about != "" {
            e.description = about;
            let systems = systems_of(about);
            if systems.len() > 0 { e.systems = systems; }
        }
        out.push(e);
    }
    out
}
