// Icons for emulators whose listing gives none, looked up where the app is already published:
// the IzzyOnDroid and F-Droid listings of its Android app id, then the avatar of the GitHub
// organisation named after the project (`azahar-emu/azahar`; a developer's own avatar is
// usually a photo, so not that). `app` is #{ id, name, kind, repo, forge, android_package }.

fn alnum() { "abcdefghijklmnopqrstuvwxyz0123456789" }

// An Android app id: dotted letters, digits and underscores, nothing that changes an address.
fn is_package(p) {
    if !p.contains(".") { return false; }
    for c in p.to_lower().chars() {
        if !alnum().contains(c) && c != '.' && c != '_' { return false; }
    }
    true
}

// Lowercase letters and digits only, less an ending like "emu" or "project".
fn simple(s) {
    let out = "";
    for c in s.to_lower().chars() {
        if alnum().contains(c) { out += c; }
    }
    for end in ["emulator", "project", "team", "emu", "org", "dev"] {
        if out.ends_with(end) && out.len() - end.len() >= 3 {
            return out.sub_string(0, out.len() - end.len());
        }
    }
    out
}

// Whether a repository's owner is the project itself (`ppsspp/ppsspp`, `dolphin-emu/dolphin`,
// `RPCSX/rpcsx-ui-android`) rather than a developer.
fn named_after_project(owner, repo) {
    for c in owner.to_lower().chars() {
        if !alnum().contains(c) && c != '-' && c != '_' && c != '.' { return false; }
    }
    let o = simple(owner);
    o.len() >= 3 && simple(repo).starts_with(o)
}

fn icons(app, data) {
    if app.kind != "emulator" { return []; }
    let out = [];
    let p = app.android_package;
    if p != () && is_package(p) {
        out.push("https://apt.izzysoft.de/fdroid/repo/" + p + "/en-US/icon.png");
        out.push("https://f-droid.org/repo/" + p + "/en-US/icon.png");
    }
    if app.forge == "github.com" && app.repo.contains("/") {
        let parts = app.repo.split("/");
        if named_after_project(parts[0], parts[1]) {
            out.push("https://github.com/" + parts[0] + ".png?size=128");
        }
    }
    out
}
