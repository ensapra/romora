// Retro Launcher (https://github.com/RetroPortingToolKit/Retro-Launcher): its catalog,
// Retro-Catalog, documented in SCHEMA.md and published as catalog.zip (index.json plus one
// file per title). Most titles are built from source on the player's computer by Retro
// Launcher's own toolchain; Romora only installs titles that ship ready-made builds, and
// lists the others as not installable.

fn platform_of(os) {
    switch os {
        "windows" => "windows-x86_64",
        "linux" => "linux-x86_64",
        "macos" => "macos",
        _ => ""
    }
}

fn catalog(r, ctx) {
    let files = r.catalog;
    let prefix = "";
    if files["index.json"] == () {
        for k in files.keys() {
            if k.ends_with("/index.json") { prefix = k.sub_string(0, k.len() - 10); break; }
        }
    }
    let index = files[prefix + "index.json"];
    if index == () { throw "catalog.zip has no index.json"; }
    let out = [];
    for platform in index.platforms.keys() {
        let p = index.platforms[platform];
        let defaults = if index.platform_defaults == () { () } else { index.platform_defaults[platform] };
        for id in p.titles {
            let t = files[prefix + p.dir + "/" + id + ".json"];
            if t == () || t.release == () || t.release.github == () { continue; }
            let game = #{ title: t.name, platform: t.platform };
            if t.rom_identity != () && t.rom_identity.sha1 != () { game.sha1 = t.rom_identity.sha1; }
            let e = #{
                id: t.id,
                name: t.name,
                kind: "port",
                method: if t.kind == "decomp" { "decomp" } else { "recomp" },
                description: t.description,
                source: #{ repo: t.release.github },
                homepage: if t.homepage != () { t.homepage } else { "https://github.com/" + t.release.github },
                games: [game],
                builds: [],
            };
            let needs = "Your own " + t.name;
            if t.rom_extensions != () && t.rom_extensions.len() > 0 { 
                let list = "";
                for x in t.rom_extensions { list += if list == "" { x } else { ", " + x }; }
                needs += " (" + list + ")";
            }
            let bios = if t.bios_identity != () { t.bios_identity } else if defaults != () { defaults.bios_identity } else { () };
            if bios != () && bios.required == true { needs += ", and the console's BIOS"; }
            e.requires = needs;
            let globs = if t.release.asset_glob == () { #{} } else { t.release.asset_glob };
            let launch = if t.launch == () { #{} } else { t.launch };
            for os in ["windows", "linux", "macos"] {
                let g = globs[os];
                let exe = launch[os];
                if type_of(g) != "string" || g == "" || type_of(exe) != "string" || exe == "" { continue; }
                e.builds.push(#{ platform: platform_of(os), glob: g, executable: exe });
            }
            if t.build != () && t.build.enabled == true {
                e.unsupported = "Retro Launcher builds it from source on your computer; Romora can't yet.";
            }
            out.push(e);
        }
    }
    out
}
