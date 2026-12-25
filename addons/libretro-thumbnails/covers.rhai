// Box art, title screens and in-game pictures from libretro's thumbnail server, found by console and by the
// game's No-Intro / Redump name, with libretro's GitHub copy of the same files after each
// (the server doesn't answer everyone). `game` is #{ console, names, title, kind }; `data` is
// systems.json (Romora's console slug -> libretro system folder).

fn server() { "https://thumbnails.libretro.com/" }
fn mirror() { "https://raw.githubusercontent.com/libretro-thumbnails/" }
fn regions() { ["(USA)", "(USA, Europe)", "(World)", "(Europe)", "(Japan, USA)", "(Japan)"] }

// The dump names a game's own region goes by, from the first tag of its name that is a region:
// "Pikmin (Europe) (Rev 1)" and "Pikmin (E)" -> "(Europe)" and those that include it.
fn own_regions(name) {
    let europe = ["(Europe)", "(USA, Europe)", "(Europe, Australia)", "(World)"];
    let tags = name.split("(");
    for i in range(1, tags.len()) {
        let tag = tags[i].split(")")[0];
        let first = tag.split(",")[0];
        first.trim();
        let own = switch first {
            "USA" | "U" | "US" | "Canada" => ["(USA)", "(USA, Europe)", "(World)"],
            "Europe" | "E" | "EU" | "PAL" | "Australia" => europe,
            "Japan" | "J" | "JP" => ["(Japan)", "(Japan, USA)", "(World)"],
            "World" | "W" => ["(World)", "(USA, Europe)"],
            "Germany" | "France" | "Spain" | "Italy" | "UK" | "Netherlands" | "Sweden" => ["(" + first + ")"] + europe,
            "Korea" | "Asia" | "China" | "Taiwan" | "Brazil" => ["(" + first + ")"],
            _ => []
        };
        if !own.is_empty() { return own; }
    }
    []
}

// A dump name without its tags.
fn without_tags(name) {
    let plain = name.split("(")[0].split("[")[0];
    plain.trim();
    plain
}

// libretro swaps these characters for "_" in file names.
fn file_name(name) {
    let out = "";
    for c in name.chars() {
        out += if "&*/:`<>?\\|\"".contains(c) { "_" } else { c.to_string() };
    }
    out
}

// "The Legend of Zelda: Majora's Mask" -> "Legend of Zelda, The - Majora's Mask" (and the
// plain form), as No-Intro names games.
fn no_intro_names(title) {
    let plain = strip_accents(title);
    plain.trim();
    let parts = plain.split(": ");
    let main = parts[0];
    let rest = if parts.len() > 1 { parts.extract(1) } else { [] };
    let moved = if main.to_lower().starts_with("the ") { main.sub_string(4) + ", The" } else { main };
    let a = [moved] + rest;
    let b = [main] + rest;
    let out = [a.reduce(|s, x| if s == () { x } else { s + " - " + x })];
    let second = b.reduce(|s, x| if s == () { x } else { s + " - " + x });
    if !out.contains(second) { out.push(second); }
    out
}

fn covers(game, data) {
    let system = data[game.console];
    if system == () { return []; }
    let folder = switch game.kind { "title" => "Named_Titles", "snap" => "Named_Snaps", _ => "Named_Boxarts" };
    let names = [];
    for n in game.names { names.push(n); }
    // A name that isn't exactly libretro's ("(Rev 1)", "(E)"): the box of the game's own region,
    // before any other region's.
    for n in game.names {
        for r in own_regions(n) {
            let own = without_tags(n) + " " + r;
            if !names.contains(own) { names.push(own); }
        }
    }
    if names.is_empty() && game.title != () {
        // Only a title is known (a ported game): guess the dump names, fewer for box art,
        // since a tile waits on each miss.
        let regions = if game.kind == "boxart" { regions().extract(0, 3) } else { regions() };
        names = [];
        for n in no_intro_names(game.title) {
            for r in regions { names.push(n + " " + r); }
        }
    }
    let out = [];
    let repo = system;
    repo.replace(" ", "_");
    for n in names {
        let file = url_encode(file_name(n) + ".png");
        out.push(server() + url_encode(system) + "/" + folder + "/" + file);
        out.push(mirror() + url_encode(repo) + "/master/" + folder + "/" + file);
    }
    out
}
