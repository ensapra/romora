// ES-DE (https://gitlab.com/es-de/emulationstation-de, MIT): its systems files say how each
// emulator is started per console, and its Android find rules name each emulator app and
// activity. This turns them into launch details for the emulators Romora knows by repository.
// Only plain commands are taken: one that needs anything Romora doesn't have (a game id, a
// start folder trick, a typed Android extra) is left out rather than half-used, and
// fullscreen switches are dropped because the player's window setting decides that.

// ES-DE emulator name -> the project's repository. Android apps are often other projects.
fn desktop_projects() {
    #{
        "ARES": #{ repo: "ares-emulator/ares", name: "ares" },
        "AZAHAR": #{ repo: "azahar-emu/azahar", name: "Azahar" },
        "CEMU": #{ repo: "cemu-project/Cemu", name: "Cemu" },
        "CXBX-RELOADED": #{ repo: "Cxbx-Reloaded/Cxbx-Reloaded", name: "Cxbx-Reloaded" },
        "DOLPHIN": #{ repo: "dolphin-emu/dolphin", name: "Dolphin" },
        "DUCKSTATION": #{ repo: "stenzek/duckstation", name: "DuckStation" },
        "EDEN": #{ repo: "eden-emu/eden", forge: "git.eden-emu.dev", name: "Eden" },
        "FLYCAST": #{ repo: "flyinghead/flycast", name: "Flycast" },
        "GOPHER64": #{ repo: "gopher64/gopher64", name: "Gopher64" },
        "MELONDS": #{ repo: "melonDS-emu/melonDS", name: "melonDS" },
        "MESEN": #{ repo: "SourMesen/Mesen2", name: "Mesen" },
        "MGBA": #{ repo: "mgba-emu/mgba", name: "mGBA" },
        "PCSX2": #{ repo: "PCSX2/pcsx2", name: "PCSX2" },
        "PPSSPP": #{ repo: "hrydgard/ppsspp", name: "PPSSPP" },
        "RETROARCH": #{ repo: "libretro/RetroArch", name: "RetroArch" },
        "ROSALIES-MUPEN-GUI": #{ repo: "Rosalie241/RMG", name: "Rosalie's Mupen GUI" },
        "RPCS3": #{ repo: "RPCS3/rpcs3", name: "RPCS3" },
        "SAMEBOY": #{ repo: "LIJI32/SameBoy", name: "SameBoy" },
        "SHADPS4": #{ repo: "shadps4-emu/shadPS4", name: "shadPS4" },
        "SKYEMU": #{ repo: "skylersaleh/SkyEmu", name: "SkyEmu" },
        "SNES9X": #{ repo: "snes9xgit/snes9x", name: "Snes9x" },
        "STELLA": #{ repo: "stella-emu/stella", name: "Stella" },
        "SUPERMODEL": #{ repo: "trzy/Supermodel", name: "Supermodel" },
        "VITA3K": #{ repo: "Vita3K/Vita3K", name: "Vita3K" },
        "XEMU": #{ repo: "xemu-project/xemu", name: "xemu" },
        "XENIA": #{ repo: "xenia-canary/xenia-canary", name: "Xenia Canary" },
        "YMIR": #{ repo: "StrikerX3/Ymir", name: "Ymir" },
    }
}

fn android_projects() {
    #{
        "APS3E": #{ repo: "aenu1/aps3e", name: "aPS3e" },
        "ARMSX2": #{ repo: "ARMSX2/ARMSX2", name: "ARMSX2" },
        "AZAHAR": #{ repo: "azahar-emu/azahar", name: "Azahar" },
        "CEMU": #{ repo: "cemu-project/Cemu", name: "Cemu" },
        "CITRA-MMJ": #{ repo: "weihuoya/citra", name: "Citra MMJ" },
        "DOLPHIN": #{ repo: "dolphin-emu/dolphin", name: "Dolphin" },
        "DUCKSTATION": #{ repo: "stenzek/duckstation", name: "DuckStation" },
        "EDEN": #{ repo: "eden-emu/eden", forge: "git.eden-emu.dev", name: "Eden" },
        "FLYCAST": #{ repo: "flyinghead/flycast", name: "Flycast" },
        "MAME4DROID-2024": #{ repo: "seleuco/MAME4droid-current", name: "MAME4droid" },
        "MELONDS": #{ repo: "rafaelvcaetano/melonDS-android", name: "melonDS" },
        "PPSSPP": #{ repo: "hrydgard/ppsspp", name: "PPSSPP" },
        "RETROARCH": #{ repo: "libretro/RetroArch", name: "RetroArch" },
        "SKYEMU": #{ repo: "skylersaleh/SkyEmu", name: "SkyEmu" },
        "VITA3K": #{ repo: "Vita3K/Vita3K", name: "Vita3K" },
    }
}

fn child(node, tag) {
    for c in node.children { if c.tag == tag { return c; } }
    ()
}

fn trimmed(s) {
    let t = s;
    t.trim();
    t
}

// A command split into words; double quotes keep spaces together and are removed.
fn words(cmd) {
    let out = [];
    let cur = "";
    let quoted = false;
    let any = false;
    for ch in cmd.chars() {
        if ch == '"' { quoted = !quoted; any = true; continue; }
        if (ch == ' ' || ch == '\t') && !quoted {
            if any || cur != "" { out.push(cur); }
            cur = "";
            any = false;
        } else {
            cur += ch;
        }
    }
    if any || cur != "" { out.push(cur); }
    out
}

// Every (console, command) pair of a systems file, as #{ system, words }.
fn commands(doc) {
    let out = [];
    for sys in doc.children {
        if sys.tag != "system" { continue; }
        let n = child(sys, "name");
        if n == () { continue; }
        let slug = console_slug(trimmed(n.text));
        if slug == "" { continue; }
        for c in sys.children {
            if c.tag == "command" { out.push(#{ system: slug, words: words(trimmed(c.text)) }); }
        }
    }
    out
}

// The emulator a command starts (`%EMULATOR_X%`), and where its own words begin.
fn emulator_of(w) {
    let i = 0;
    if w.len() > 0 && w[0].starts_with("%STARTDIR%=") { i = 1; }
    if i >= w.len() { return #{ name: "", from: 0 }; }
    let first = w[i];
    if !first.starts_with("%EMULATOR_") || !first.ends_with("%") { return #{ name: "", from: 0 }; }
    #{ name: first.sub_string(10, first.len() - 11), from: i + 1 }
}

fn is_fullscreen_switch(word) {
    let w = word.to_lower();
    w == "-f" || w == "-fullscreen" || w == "--fullscreen" || w == "-fs"
}

// Desktop arguments, with the ROM as {rom}, or () when the command needs more than that.
fn desktop_args(w, from) {
    let args = [];
    let i = from;
    while i < w.len() {
        let word = w[i];
        i += 1;
        if is_fullscreen_switch(word) {
            // `--fullscreen true` style: drop the value too.
            if i < w.len() && (w[i] == "true" || w[i] == "false" || w[i] == "1" || w[i] == "0") { i += 1; }
            continue;
        }
        if word == "%ROM%" { args.push("{rom}"); continue; }
        if word.contains("%") { return (); }
        args.push(word);
    }
    if !args.contains("{rom}") { return (); }
    args
}

// An Android value with ES-DE's placeholders turned into Romora's, or () when one is unknown.
fn android_value(v) {
    let out = v;
    if out.contains("%ROMSAF%") || out.contains("%ROMPROVIDER%") {
        out.replace("%ROMSAF%", "{rom_uri}");
        out.replace("%ROMPROVIDER%", "{rom_uri}");
    }
    out.replace("%ROM%", "{rom}");
    out.replace("%ANDROIDPACKAGE%", "{package}");
    out.replace("%INTERNALDATA%", "/data/data");
    out.replace("%EXTERNALDATA%", "/storage/emulated/0");
    if out.contains("%") { return (); }
    out
}

// An Android launch from a command's words, or () when it uses something Romora can't pass.
fn android_launch(w, from, app) {
    let launch = #{ "package": app.pkg, activity: app.activity, data: "", extras: #{} };
    let core = "";
    let i = from;
    while i < w.len() {
        let word = w[i];
        i += 1;
        if word.starts_with("%ACTIVITY_") || word.starts_with("%CATEGORY%=") { continue; }
        let eq = word.index_of("%=");
        if eq < 0 { return (); }
        let key = word.sub_string(0, eq + 1);
        // A boolean extra set to false is what the app assumes when it is missing.
        if key.starts_with("%EXTRABOOL_") && word.sub_string(eq + 2).to_lower() == "false" { continue; }
        let value = android_value(word.sub_string(eq + 2));
        if value == () { return (); }
        if key == "%ACTION%" { launch.action = value; continue; }
        if key == "%DATA%" { launch.data = value; continue; }
        if key.starts_with("%EXTRA_") {
            let name = key.sub_string(7, key.len() - 8);
            // RetroArch: the core becomes {core}, chosen per console.
            if name == "LIBRETRO" {
                let at = value.index_of("/cores/");
                let end = value.index_of("_libretro_android.so");
                if at >= 0 && end > at {
                    core = value.sub_string(at + 7, end - at - 7);
                    value = value.sub_string(0, at + 7) + "{core}" + value.sub_string(end);
                }
            }
            launch.extras[name] = value;
            continue;
        }
        // Typed extras (booleans, numbers, arrays) can't be passed yet.
        return ();
    }
    // A plain path ({rom}, not {rom_uri}) needs the ROM where the app can read it.
    let all = launch.data;
    for v in launch.extras.values() { all += " " + v; }
    if all.contains("{rom}") { launch.rom_path = true; }
    #{ launch: launch, core: core }
}

// "PIZZA-BOY-GBA" -> "Pizza Boy Gba": a readable name for an app no table names.
fn emulator_name(name) {
    let out = "";
    for w in name.split("-") {
        if out != "" { out += " "; }
        let lower = w.to_lower();
        out += if lower.len() > 0 { lower.sub_string(0, 1).to_upper() + lower.sub_string(1) } else { "" };
    }
    out
}

fn project_entry(projects, name, out) {
    let p = projects[name];
    let id = p.repo.to_lower();
    id.replace("/", "--");
    // An app with no known repository (closed, or only in an app store) is matched to what
    // other Addons list by its Android app id.
    if id == "" { id = "android--" + p.pkg.to_lower(); }
    if !out.contains(id) {
        let source = #{ repo: p.repo };
        if p.forge != () { source.forge = p.forge; }
        out[id] = #{ id: id, name: p.name, kind: "emulator", source: source, systems: [], builds: [], desktop: #{}, android: () };
    }
    out[id]
}

fn catalog(r, ctx) {
    let found = #{};

    // Desktop: one argument list per emulator and platform, only when every console agrees.
    let desktop = desktop_projects();
    for os in ["windows", "linux", "macos"] {
        let seen = #{};
        for c in commands(r[os + "_systems"]) {
            let e = emulator_of(c.words);
            if e.name == "" || !desktop.contains(e.name) { continue; }
            let args = desktop_args(c.words, e.from);
            let key = e.name;
            if !seen.contains(key) { seen[key] = #{ args: args, ok: args != (), systems: [] }; }
            let s = seen[key];
            if args == () || s.args == () || args != s.args { s.ok = false; }
            if !s.systems.contains(c.system) { s.systems.push(c.system); }
            seen[key] = s;
        }
        for name in seen.keys() {
            let s = seen[name];
            let entry = project_entry(desktop, name, found);
            for sys in s.systems { if !entry.systems.contains(sys) { entry.systems.push(sys); } }
            if s.ok {
                let platforms = switch os {
                    "windows" => ["windows-x86_64"],
                    "linux" => ["linux-x86_64", "linux-aarch64"],
                    _ => ["macos", "macos-aarch64", "macos-x86_64"]
                };
                for p in platforms { entry.builds.push(#{ platform: p, args: s.args }); }
            }
            found[entry.id] = entry;
        }
    }

    // Android: the app and activity from the find rules, the intent from the commands.
    let android = android_projects();
    let apps = #{};
    // Every app id a rule names (free and paid editions), for apps known only by their id.
    let variants = #{};
    for emu in r.android_rules.children {
        if emu.tag != "emulator" { continue; }
        for rule in emu.children {
            if rule.tag != "rule" || rule.attrs["type"] != "androidpackage" { continue; }
            for e in rule.children {
                let t = trimmed(e.text);
                let slash = t.index_of("/");
                if e.tag != "entry" || slash <= 0 { continue; }
                let app = #{ pkg: t.sub_string(0, slash), activity: t.sub_string(slash + 1) };
                if !apps.contains(emu.attrs.name) { apps[emu.attrs.name] = app; variants[emu.attrs.name] = []; }
                let v = variants[emu.attrs.name];
                v.push(app);
                variants[emu.attrs.name] = v;
            }
        }
    }
    let launches = #{};
    for c in commands(r.android_systems) {
        let e = emulator_of(c.words);
        if e.name == "" || !apps.contains(e.name) { continue; }
        let got = android_launch(c.words, e.from, apps[e.name]);
        if got == () { continue; }
        if !launches.contains(e.name) { launches[e.name] = #{ launch: got.launch, cores: #{}, systems: [] }; }
        let l = launches[e.name];
        if got.core != "" && !l.cores.contains(c.system) { l.cores[c.system] = got.core; }
        if !l.systems.contains(c.system) { l.systems.push(c.system); }
        launches[e.name] = l;
    }
    for name in launches.keys() {
        let l = launches[name];
        let launch = l.launch;
        if l.cores.len() > 0 { launch.cores = l.cores; }
        if android.contains(name) {
            let entry = project_entry(android, name, found);
            for sys in l.systems { if !entry.systems.contains(sys) { entry.systems.push(sys); } }
            entry.builds.push(#{ platform: "android", android: launch });
            found[entry.id] = entry;
            continue;
        }
        // No known repository: one entry per app id, each found by that id.
        for app in variants[name] {
            let key = name + "/" + app.pkg;
            let projects = #{};
            projects[key] = #{ repo: "", name: emulator_name(name), pkg: app.pkg };
            let entry = project_entry(projects, key, found);
            for sys in l.systems { if !entry.systems.contains(sys) { entry.systems.push(sys); } }
            let mine = launch;
            mine["package"] = app.pkg;
            mine.activity = app.activity;
            if entry.builds.len() == 0 { entry.builds.push(#{ platform: "android", android: mine }); }
            found[entry.id] = entry;
        }
    }

    let out = [];
    for id in found.keys() {
        let e = found[id];
        if e.builds.len() == 0 || e.systems.len() == 0 { continue; }
        e.remove("desktop");
        e.remove("android");
        out.push(e);
    }
    out
}
