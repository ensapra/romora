// Box art from the English Wikipedia: a game's article shows its cover at the top. Searched by
// title, console and "video game". Only an article about a game with the same title counts,
// and the one whose opening names the console earliest wins, so the 1998 game and its 2026
// remake each get their own box (`game` is #{ console, console_name, names, title, kind }).

fn api() { "https://en.wikipedia.org/w/api.php?action=query&format=json&formatversion=2" }

fn covers(game, data) {
    // Articles show the box, not title screens or play pictures. A dump name alone is looked
    // up again by its title, so only title queries search.
    if game.kind != "boxart" || game.title == () || game.title == "" { return []; }
    let words = game.title + " " + game.console_name + " video game";
    [#{ search: api() + "&generator=search&gsrnamespace=0&gsrlimit=5"
        + "&prop=pageimages%7Cdescription%7Cextracts&exintro=1&explaintext=1&exsentences=3&exlimit=5"
        + "&piprop=thumbnail%7Coriginal&pithumbsize=600&pilicense=any"
        + "&gsrsearch=" + url_encode(words) }]
}

// Where the text first names the console, or -1. "Nintendo Switch" isn't found in "Nintendo
// Switch 2".
fn mention(text, name) {
    if name == () || name == "" { return -1; }
    let n = name.len();
    let at = text.index_of(name);
    while at >= 0 {
        let next = text.sub_string(at + n, 2);
        let numbered = next.len() == 2 && next[0] == ' ' && "0123456789".contains(next[1]);
        if !numbered { return at; }
        at = text.index_of(name, at + 1);
    }
    -1
}

fn pick(answer, game, data) {
    if type_of(answer) != "map" || !("query" in answer) || !("pages" in answer.query) { return []; }
    let console = if game.console_name == () { "" } else { game.console_name.to_lower() };
    let found = [];
    for p in answer.query.pages {
        let about = if "description" in p && p.description != () { p.description.to_lower() } else { "" };
        if !about.contains("game") || !same_title(p.title, game.title) { continue; }
        let intro = if "extract" in p && p.extract != () { p.extract.to_lower() } else { "" };
        let at = mention(intro, console);
        // Wikipedia's own ranking breaks ties and orders articles that don't name the console.
        let rank = if at >= 0 { at * 10 + p.index } else { 1000000 + p.index };
        let urls = [];
        if "thumbnail" in p { urls.push(p.thumbnail.source); }
        if "original" in p { urls.push(p.original.source); }
        if !urls.is_empty() { found.push(#{ rank: rank, urls: urls }); }
    }
    found.sort(|a, b| a.rank - b.rank);
    let out = [];
    for f in found { out += f.urls; }
    out
}
