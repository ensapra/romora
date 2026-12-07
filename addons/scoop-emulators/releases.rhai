// The current Windows download of one emulator, from its Scoop manifest: one release, one file,
// checked by the SHA-256 the bucket keeps. Scoop keeps no history, so older versions are not offered.

fn releases(m, entry, ctx) {
    let a = if type_of(m.architecture) == "map" && type_of(m.architecture["64bit"]) == "map" { m.architecture["64bit"] } else { m };
    let url = a.url;
    let hash = a.hash;
    if type_of(url) != "string" || !url.starts_with("https://") || url.contains("#") || type_of(hash) != "string" { return []; }
    if hash.starts_with("sha256:") { hash = hash.sub_string(7); }
    if hash.len() != 64 { return []; }
    let name = url.split("/")[-1];
    let q = name.index_of("?");
    if q >= 0 { name = name.sub_string(0, q); }
    let version = if type_of(m.version) == "string" { m.version } else { "latest" };
    let channel = if version == "nightly" { "nightly" } else { "stable" };
    [#{ version: version, channel: channel, assets: [#{ name: name, url: url, size: 0, sha256: hash.to_lower(), platform: "windows-x86_64" }] }]
}
