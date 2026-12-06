// Quiver's verified releases of one app (/apps/{slug}/releases). Each file carries its OS,
// architecture and SHA-256, so builds need no file-name pattern.

fn platform_of(os, arch) {
    let arm = arch == "arm64" || arch == "aarch64";
    switch os {
        "windows" => if arm { "" } else { "windows-x86_64" },
        "linux" => if arm { "linux-aarch64" } else { "linux-x86_64" },
        "macos" => if arm { "macos-aarch64" } else if arch == "x64" || arch == "x86_64" { "macos-x86_64" } else { "macos" },
        "android" => "android",
        _ => ""
    }
}

// Archives and AppImages first: setup programs (.exe, .msi) need clicks Romora can't make.
fn rank(a) {
    let n = a.filename.to_lower();
    if n.ends_with(".msi") || (n.ends_with(".exe") && n.contains("setup")) { 3 }
    else if a.architecture == "unknown" { 1 }
    else { 0 }
}

fn releases(r, entry, ctx) {
    let out = [];
    for rel in r.items {
        let assets = [];
        for a in rel.assets {
            if a.url == () || a.checksum == () || !a.checksum.starts_with("sha256:") { continue; }
            let p = platform_of(a.os, a.architecture);
            if p == "" { continue; }
            assets.push(#{ name: a.filename, url: a.url, size: if a.size == () { 0 } else { a.size.to_int() }, sha256: a.checksum.sub_string(7), platform: p, rank: rank(a) });
        }
        assets.sort(|x, y| x.rank - y.rank);
        let tag = rel.version.to_lower();
        let channel = if tag.contains("nightly") { "nightly" } else if rel.prerelease { "prerelease" } else { "stable" };
        out.push(#{ version: rel.version, channel: channel, assets: assets, published: if rel.releasedAt == () { () } else { (rel.releasedAt / 1000).to_int() } });
    }
    out
}
