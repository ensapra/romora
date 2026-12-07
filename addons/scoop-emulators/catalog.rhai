// Scoop Emulators (https://github.com/borger/scoop-emulators, MIT): one JSON manifest per
// emulator in bucket/, each with the current Windows download and its hash, kept up to date by
// the bucket's own bot. Romora lists the stable ones; development, nightly and beta variants,
// system software and non-emulators are left out. The download itself comes from releases.rhai.

// Ids that aren't emulators, or that Romora can't install from this bucket.
fn skipped() { ["ps3-system-software", "psv-system-software", "steam-rom-manager", "mednaffe", "ryujinx", "ryujinx-canary", "shadps4"] }

// Where the bucket's links point somewhere other than the project's own repository.
fn repos() { #{
    "retroarch": "libretro/RetroArch",
    "vita3k": "Vita3K/Vita3K",
    "ppsspp": "hrydgard/ppsspp",
    "mednafen": "",
    "redream": "",
} }

fn names() { #{
    "ares": "ares", "azahar": "Azahar", "bsnes": "bsnes", "bsnes-mt": "bsnes-mt", "cemu": "Cemu",
    "cxbx-reloaded": "Cxbx-Reloaded", "dolphin": "Dolphin", "duckstation": "DuckStation", "eden": "Eden",
    "eglantine": "Eglantine", "fceux": "FCEUX", "flycast": "Flycast", "fritchii": "Fritchii", "gopher64": "gopher64",
    "lichii": "Lichii", "mame": "MAME", "melonds": "melonDS", "mesen": "Mesen", "mesen-s": "Mesen-S", "mgba": "mGBA",
    "mupen64plus": "Mupen64Plus", "pcsx2": "PCSX2", "ppsspp": "PPSSPP", "retroarch": "RetroArch", "rmg": "Rosalie's Mupen GUI",
    "rpcs3": "RPCS3", "sameboy": "SameBoy", "scummvm": "ScummVM", "snes9x": "Snes9x", "visualboyadvance-m": "VisualBoyAdvance-M",
    "vita3k": "Vita3K", "xemu": "xemu", "xenia": "Xenia", "xenia-canary": "Xenia Canary", "xenia-edge": "Xenia Edge", "zakantine": "Zakantine",
} }

// `owner/repo` and, off GitHub, the Forgejo/Gitea host, from a link into a repository.
fn repo_of(url) {
    if type_of(url) != "string" { return (); }
    let gh = github_repo(url);
    if gh != "" { return #{ repo: gh }; }
    if url.starts_with("https://api.github.com/repos/") {
        let p = url.sub_string(29).split("/");
        if p.len() >= 2 { return #{ repo: p[0] + "/" + p[1] }; }
    }
    // Forgejo and Gitea: https://host/owner/repo/(raw|src)/branch/...
    if url.starts_with("https://") && (url.contains("/raw/branch/") || url.contains("/src/branch/")) {
        let p = url.sub_string(8).split("/");
        if p.len() >= 3 { return #{ repo: p[1] + "/" + p[2], forge: p[0] }; }
    }
    ()
}

fn source_of(id, m) {
    let repos = repos();
    if id in repos {
        let r = repos[id];
        return if r == "" { () } else { #{ repo: r } };
    }
    let lic = if type_of(m.license) == "map" { m.license.url } else { () };
    let checkver = if type_of(m.checkver) == "map" { m.checkver } else { #{} };
    for u in [lic, m.homepage, checkver.github, checkver.url, download_of(m).url] {
        let s = repo_of(u);
        if s != () { return s; }
    }
    ()
}

fn download_of(m) {
    let a = if type_of(m.architecture) == "map" && type_of(m.architecture["64bit"]) == "map" { m.architecture["64bit"] } else { m };
    #{ url: a.url, hash: a.hash }
}

fn program_of(m) {
    if type_of(m.shortcuts) == "array" && m.shortcuts.len() > 0 && type_of(m.shortcuts[0]) == "array" { return m.shortcuts[0][0]; }
    let b = m.bin;
    if type_of(b) == "string" { return b; }
    if type_of(b) == "array" && b.len() > 0 {
        let f = b[0];
        if type_of(f) == "string" { return f; }
        if type_of(f) == "array" && f.len() > 0 { return f[0]; }
    }
    ()
}

// A download Romora can take: one https file with a SHA-256, not renamed by Scoop (`#/`).
fn usable(d) {
    type_of(d.url) == "string" && d.url.starts_with("https://") && !d.url.contains("#")
        && type_of(d.hash) == "string" && (d.hash.len() == 64 || (d.hash.starts_with("sha256:") && d.hash.len() == 71))
}

fn catalog(r, ctx) {
    let out = [];
    let skipped = skipped();
    let names = names();
    for path in r.bucket.keys() {
        if !path.contains("/bucket/") { continue; }
        let id = path.split("/")[-1];
        id = id.sub_string(0, id.len() - 5);
        if id in skipped { continue; }
        if id.ends_with("-dev") || id.ends_with("-nightly") || id.ends_with("-beta") || id.ends_with("-preview") { continue; }
        let m = r.bucket[path];
        if type_of(m) != "map" { continue; }
        let source = source_of(id, m);
        if source == () { continue; }
        let d = download_of(m);
        let build = #{ platform: "windows-x86_64" };
        let exe = program_of(m);
        if type_of(exe) == "string" && exe != "" { build.executable = exe; }
        let e = #{
            id: id,
            name: if id in names { names[id] } else { id },
            kind: "emulator",
            source: source,
            homepage: "https://github.com/borger/scoop-emulators/blob/master/bucket/" + id + ".json",
            builds: [build],
        };
        if type_of(m.description) == "string" { e.description = m.description; }
        if type_of(m.license) == "string" { e.license = m.license; }
        else if type_of(m.license) == "map" && type_of(m.license.identifier) == "string" { e.license = m.license.identifier; }
        if !usable(d) {
            e.unsupported = "Its Windows download has no SHA-256 or comes as an installer Romora can't unpack.";
        }
        out.push(e);
    }
    out
}
