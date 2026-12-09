// Box art, title screens and in-game pictures from libretro's thumbnail server, found by console and by the
// game's No-Intro / Redump name, with libretro's GitHub copy of the same files after each
// (the server doesn't answer everyone). `game` is #{ console, names, title, kind }; `data` is
// systems.json (Romora's console slug -> libretro system folder).

fn server() { "https://thumbnails.libretro.com/" }
fn mirror() { "https://raw.githubusercontent.com/libretro-thumbnails/" }
fn regions() { ["(USA)", "(USA, Europe)", "(World)", "(Europe)", "(Japan, USA)", "(Japan)"] }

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
    let names = game.names;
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
