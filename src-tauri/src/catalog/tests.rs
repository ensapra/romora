use super::*;
use serde_json::json;

/// An entry as a test Addon would return it.
pub fn entry(v: serde_json::Value) -> Manifest {
    Manifest::from_addon(v, "test").unwrap()
}

/// An entry written in TOML, as the older catalog files were (`[source] github = …`).
pub fn toml_entry(text: &str) -> Manifest {
    let v: toml::Value = toml::from_str(text).unwrap();
    let mut j = serde_json::to_value(v).unwrap();
    if let Some(repo) = j["source"].as_object_mut().and_then(|s| s.remove("github")) {
        j["source"]["repo"] = repo;
    }
    entry(j)
}

/// Every entry of the built-in Romora Addon, as setup data for what any Addon lists.
pub fn profiles() -> Vec<Manifest> {
    let pkg = crate::addons::package::bundled().into_iter().find(|p| p.manifest.id == "romora").unwrap();
    let (entries, report) = crate::addons::read_catalog(&pkg, Default::default()).unwrap();
    assert_eq!(report.skipped, 0, "{:?}", report.problems);
    entries
}

/// The entries the built-in Romora Addon lists itself (emulators no other source has).
pub fn own_list() -> Vec<Manifest> {
    let pkg = crate::addons::package::bundled().into_iter().find(|p| p.manifest.id == "romora").unwrap();
    crate::addons::read_catalog(&pkg, Default::default()).unwrap().0.into_iter().filter(|e| !e.setup_only).collect()
}

/// An entry of the built-in Romora Addon, by its id there (`duckstation`).
pub fn profile(id: &str) -> Manifest {
    profiles().into_iter().find(|m| m.source_id == id).unwrap_or_else(|| panic!("no profile {id}"))
}

fn emu() -> serde_json::Value {
    json!({ "id": "x", "name": "X", "kind": "emulator", "systems": ["psx"], "source": { "repo": "A/b" } })
}

#[test]
fn ids_come_from_the_repository() {
    let m = entry(emu());
    assert_eq!((m.id.as_str(), m.source_id.as_str(), m.addon.as_str()), ("a--b", "x", "test"));
    assert_eq!(m.source.key(), "github.com/a/b");
    let forge = Source { repo: "eden-emu/eden".into(), forge: Some("git.eden-emu.dev".into()), ..Default::default() };
    assert_eq!(id_for(&forge), "git.eden-emu.dev--eden-emu--eden");
    let lab = Source { repo: "g/sub/p".into(), gitlab: true, ..Default::default() };
    assert_eq!(lab.key(), "gitlab.com/g/sub/p");
}

#[test]
fn macs_fall_back_to_universal_builds() {
    let mut v = emu();
    v["builds"] = json!([{ "platform": "macos", "asset": "universal" }, { "platform": "macos-x86_64", "glob": "*intel*" }]);
    let m = entry(v);
    assert_eq!(m.build_for("macos-aarch64").unwrap().asset, "universal");
    assert_eq!(m.build_for("macos-x86_64").unwrap().glob.as_deref(), Some("*intel*"));
    assert!(m.build_for("linux-x86_64").is_none());
}

#[test]
fn refuses_bad_entries() {
    for (k, bad) in [
        ("builds", json!([{ "platform": "mac", "asset": "x" }])),
        ("builds", json!([{ "platform": "linux-x86_64", "asset": "x", "glob": "y" }])),
        ("builds", json!([{ "platform": "macos", "asset": "x", "android": { "package": "a.b" } }])),
        ("source", json!({ "repo": "nope" })),
        ("source", json!({ "repo": "../x" })),
        ("art", json!({ "icon": "http://x/a.png" })),
        ("pins", json!({ "a.zip": "abc" })),
        ("name", json!(" ")),
    ] {
        let mut v = emu();
        v[k] = bad.clone();
        assert!(Manifest::from_addon(v, "t").is_err(), "{k}: {bad}");
    }
    let port = json!({ "id": "p", "name": "P", "kind": "port", "source": { "repo": "a/b" } });
    assert!(Manifest::from_addon(port, "t").is_err(), "a port needs games");
}

#[test]
fn support_never_claims_more_than_the_entry_gives() {
    let mut v = json!({ "id": "p", "name": "P", "kind": "port", "source": { "repo": "a/b" },
        "games": [{ "platform": "n64", "title": "G" }],
        "builds": [{ "platform": "windows-x86_64", "glob": "*.zip" }] });
    let s = entry(v.clone()).support("windows-x86_64");
    assert!(s.install && !s.configure && !s.saves);
    assert_eq!(s.launch, Launch::Program);
    assert!(!entry(v.clone()).support("linux-x86_64").install);
    v["profile"] = json!({ "format": 1, "start": { "program": ["g.exe"], "args": ["{game}"] }, "game": { "label": "ROM" } });
    let s = entry(v.clone()).support("windows-x86_64");
    assert_eq!(s.launch, Launch::Direct);
    assert!(s.configure);
    v["unsupported"] = json!("Builds from source on your computer.");
    let s = entry(v).support("windows-x86_64");
    assert!(!s.install && s.notes[0].contains("source"));
}
