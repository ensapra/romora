//! The built-in Addons' own scripts, run on trimmed copies of what their sources really
//! answer (gathered 2026-12-06), and the host's failure cases.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use super::package::{self, Package};
use super::{merge, read_catalog, releases};
use crate::catalog::{Kind, Launch, Manifest};

fn addon(id: &str) -> Package {
    package::bundled().into_iter().find(|p| p.manifest.id == id).unwrap_or_else(|| panic!("no built-in Addon {id}"))
}

fn responses(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(m) => m,
        _ => panic!("responses must be an object"),
    }
}

fn find<'a>(entries: &'a [Manifest], source_id: &str) -> &'a Manifest {
    entries.iter().find(|e| e.source_id == source_id).unwrap_or_else(|| panic!("no entry {source_id}"))
}

fn recomplauncher() -> Vec<Manifest> {
    let list: Value = serde_json::from_str(include_str!("testdata/recomplauncher.json")).unwrap();
    let (entries, report) = read_catalog(&addon("recomplauncher"), responses(json!({ "list": list }))).unwrap();
    assert_eq!(report.entries, entries.len());
    entries
}

fn quiver() -> Vec<Manifest> {
    let v: Value = serde_json::from_str(include_str!("testdata/quiver.json")).unwrap();
    read_catalog(&addon("quiver"), responses(v)).unwrap().0
}

#[test]
fn built_in_addons_run_in_the_app_they_ship_with() {
    for p in package::bundled() {
        assert_eq!(p.manifest.compatible(&super::app_version()), Ok(()), "{}", p.manifest.id);
    }
}

/// Romora 0.1.2 can't read this entry's `adopt` sources. It keeps the Addon it has instead.
#[test]
fn romoras_own_list_waits_for_an_app_that_reads_it() {
    let old = semver::Version::new(0, 1, 2);
    assert!(addon("romora").manifest.compatible(&old).is_err());
}

#[test]
fn recomplauncher_handles_a_large_catalog_and_keeps_first_duplicate() {
    let fixture: Value = serde_json::from_str(include_str!("testdata/recomplauncher.json")).unwrap();
    let apps: Vec<Value> = (0..3_000).map(|i| {
        let mut app = fixture["apps"][0].clone();
        app["id"] = json!(format!("bulk-{i}"));
        // Upstream also supplies large metadata fields that Romora does not consume.
        app["unused_metadata"] = json!("x".repeat(4_096));
        app
    }).collect();
    let mut duplicate = apps[0].clone();
    duplicate["name"] = json!("A later duplicate must not replace the first entry");
    let extra = fixture["apps"][4].clone();
    let list = json!({ "apps": apps, "apps_min": [{ "apps": [duplicate, extra] }] });
    let (entries, report) = read_catalog(&addon("recomplauncher"), responses(json!({ "list": list }))).unwrap();
    assert_eq!(report.skipped, 0);
    assert_eq!(entries.len(), 3_001);
    assert_eq!(entries[0].source_id, "bulk-0");
    assert_eq!(entries[0].name, "Zelda 64: Recompiled");
    assert_eq!(entries[2_999].source_id, "bulk-2999");
    assert_eq!(entries[3_000].source_id, "dusklight");
    assert!(entries[3_000].profile.is_some());
}

#[test]
fn recomplauncher_lists_what_romora_can_and_cannot_install() {
    let entries = recomplauncher();
    // `soon` entries and entries without a repository are left out.
    assert!(entries.iter().all(|e| e.source_id != "gow2-recomp" && e.source_id != "broken"));

    let zelda = find(&entries, "zelda64recomp");
    assert_eq!(zelda.id, "zelda64recomp--zelda64recomp");
    assert_eq!(zelda.kind, Kind::Port);
    assert_eq!(zelda.games[0].platform, "n64");
    let win = zelda.build_for("windows-x86_64").unwrap();
    assert_eq!(win.glob.as_deref(), Some("Zelda64Recompiled-*-Windows.zip"));
    assert_eq!(win.executable.as_deref(), Some("Zelda64Recompiled.exe"));
    assert_eq!(zelda.pins["Zelda64Recompiled-v1.2.2-macOS.zip"].len(), 64);
    assert_eq!(zelda.added.as_deref(), Some("2026-10-26"));
    assert!(zelda.support("windows-x86_64").install);

    // A pack: the games come from its profile, with the ids the profile starts them by.
    let athelas = find(&entries, "athelas");
    let games: Vec<_> = athelas.games.iter().map(|g| (g.id.as_deref().unwrap(), g.platform.as_str())).collect();
    assert_eq!(games, [("tt", "xbox"), ("fotr", "xbox")]);
    assert!(athelas.games[1].cover.is_some(), "covers are matched by game name");
    assert_eq!(athelas.build_for("windows-x86_64").unwrap().executable, None, "it starts its own launcher");
    assert_eq!(athelas.support("windows-x86_64").launch, Launch::Direct, "the profile's start launches directly");
    assert_eq!(athelas.added.as_deref(), Some("2026-10-27"));

    // Installer-only: listed honestly, not installable, with the source's own steps.
    let xerenge = find(&entries, "xerenge");
    let support = xerenge.support("windows-x86_64");
    assert!(!support.install);
    assert!(support.notes[0].contains("setup program"));
    assert_eq!(xerenge.manual_steps.len(), 2);

    // GitLab: no releases Romora can read.
    let engage = find(&entries, "engage-pc-recomp");
    assert!(engage.source.gitlab);
    assert!(!engage.support("windows-x86_64").install);

    // Android: the app id comes along; a store-written profile is kept for releases without one.
    let dusk = find(&entries, "dusklight");
    assert_eq!(dusk.build_for("android").unwrap().android.as_ref().unwrap().package, "dev.twilitrealm.dusk");
    assert!(dusk.profile.is_some());
    assert_eq!(dusk.games[0].platform, "ngc", "consoles are named by RomM's slugs");
    assert!(!dusk.support("macos-aarch64").install, "no build for this device");

    // Apps only newer RecompLauncher versions show (`apps_min`) are listed too, Forgejo
    // projects on their own host; an id already listed is taken once.
    let rekarina = find(&entries, "rekarina");
    assert_eq!((rekarina.source.repo.as_str(), rekarina.source.forge.as_deref()), ("rekarina/rekarina", Some("git.rekarina.dev")));
    assert!(rekarina.support("windows-x86_64").install);
    assert!(find(&entries, "nookery").build_for("android").is_some());
    assert!(entries.iter().all(|e| e.source_id != "bad-forge"), "a Forgejo repo without its host is left out");
    assert_eq!(entries.iter().filter(|e| e.source_id == "zelda64recomp").count(), 1);
    assert_eq!(find(&entries, "zelda64recomp").name, "Zelda 64: Recompiled");
}

#[test]
fn quiver_joins_repositories_and_reads_ratings() {
    let entries = quiver();
    assert!(entries.iter().all(|e| e.source_id != "no-status"), "no repository, nothing to install from");
    let sm = find(&entries, "splosion-man-splosion-man-recomp");
    assert_eq!(sm.name, "'Splosion Man Recomp");
    assert_eq!(sm.id, "thefixinhixon--splosionmanrecomp");
    assert_eq!(sm.games[0].platform, "xbox360");
    let rating = sm.rating.unwrap();
    assert_eq!((rating.score, rating.count), (5.0, 2));
    assert_eq!(sm.added.as_deref(), Some("2026-11-16"));
    assert_eq!(sm.updated, Some(1_794_682_030));
    assert_eq!(sm.build_for("linux-x86_64").unwrap().executable.as_deref(), Some("SplosionMan-x86_64-*.AppImage"));
    assert_eq!(sm.art.cover.as_deref().map(|c| c.starts_with("https://cdn2.steamgriddb.com/")), Some(true));
    assert!(sm.support("linux-x86_64").install, "Quiver lists its releases, so no pattern is needed");

    let anka = find(&entries, "nintento-switch-2-emulator-anka");
    assert_eq!(anka.kind, Kind::Emulator);
    assert_eq!(anka.systems, ["switch-2", "switch"]);
    assert_eq!(anka.builds.len(), 1, "`unknown` is no platform");
}

#[test]
fn quiver_releases_keep_channels_checksums_and_platforms() {
    let pkg = addon("quiver");
    let spec = pkg.manifest.releases.as_ref().unwrap();
    let script = String::from_utf8(pkg.files[&spec.script].clone()).unwrap();
    let answer: Value = serde_json::from_str(include_str!("testdata/quiver-releases.json")).unwrap();
    let out = super::script::call(&script, "releases", vec![answer, json!({}), json!({})]).unwrap();
    let list = releases::from_script(out).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].channel, releases::Channel::Stable);
    assert_eq!(list[1].channel, releases::Channel::Prerelease);
    assert!(list[0].assets.iter().all(|a| a.sha256.is_some()), "unverified files are left out");
    assert_eq!(list[0].assets.len(), 3);

    let entries = quiver();
    let sm = find(&entries, "splosion-man-splosion-man-recomp");
    // Linux: the x64 AppImage comes before the zip Quiver can't tell the architecture of.
    let d = releases::pick(sm, &list[0], "linux-x86_64").unwrap();
    assert_eq!(d.file, "SplosionMan-x86_64-v2.3.5.AppImage");
    assert_eq!(d.digest.as_deref(), Some("sha256:f9d207e21760dcbdc0149ddf0766483567fec64b31323a9dbbc12eaf960eb9e8"));
    // Stable stays stable even when a newer prerelease exists.
    let sorted = {
        let mut l = list.clone();
        l.sort_by(|a, b| b.published.cmp(&a.published));
        l
    };
    assert_eq!(releases::choose(&sorted, None, None).unwrap().version, "v2.3.5");
    assert_eq!(releases::choose(&sorted, Some(releases::Channel::Prerelease), None).unwrap().version, "v2.4.0-beta");
}

fn es_de() -> Vec<Manifest> {
    let doc = |text: &str| super::fetch::decode(text.as_bytes(), super::manifest::Format::Xml).unwrap();
    let answers = json!({
        "android_rules": doc(include_str!("testdata/es-de/android_rules.xml")),
        "android_systems": doc(include_str!("testdata/es-de/android_systems.xml")),
        "windows_systems": doc(include_str!("testdata/es-de/windows_systems.xml")),
        "linux_systems": doc(include_str!("testdata/es-de/linux_systems.xml")),
        "macos_systems": doc(include_str!("testdata/es-de/macos_systems.xml")),
    });
    let (entries, report) = read_catalog(&addon("es-de"), responses(answers)).unwrap();
    assert_eq!(report.skipped, 0, "{:?}", report.problems);
    entries
}

#[test]
fn es_de_gives_launch_details_by_repository() {
    let entries = es_de();
    let duck = entries.iter().find(|e| e.id == "stenzek--duckstation").expect("DuckStation");
    assert_eq!(duck.kind, Kind::Emulator);
    assert!(duck.systems.contains(&"psx".to_string()));
    // Desktop: the ROM as {rom}, fullscreen left to the player's window setting.
    let win = duck.build_for("windows-x86_64").unwrap();
    assert_eq!(win.args.as_deref(), Some(&["-batch".to_string(), "{rom}".to_string()][..]));
    // Android: the app and activity from the find rules, the intent from the command.
    let a = duck.build_for("android").unwrap().android.as_ref().unwrap();
    assert_eq!(a.package, "com.github.stenzek.duckstation");
    assert_eq!(a.activity.as_deref(), Some(".EmulationActivity"));
    assert_eq!(a.extras.get("bootPath").map(String::as_str), Some("{rom_uri}"));
    // RetroArch on Android: one launch, the core chosen per console.
    let ra = entries.iter().find(|e| e.id == "libretro--retroarch").expect("RetroArch");
    let a = ra.build_for("android").unwrap().android.as_ref().unwrap();
    assert!(a.extras["LIBRETRO"].contains("{core}_libretro_android.so"), "{:?}", a.extras);
    assert!(a.cores.contains_key("psx") && a.cores.contains_key("gba"), "{:?}", a.cores);
    // ares starts each console differently, so no one argument list is taken for it.
    if let Some(ares) = entries.iter().find(|e| e.id == "ares-emulator--ares") {
        assert!(ares.builds.iter().all(|b| b.args.is_none()));
    }
}

#[test]
fn retrobios_lists_known_dumps_and_verified_bios_places() {
    let (entries, firmware, report) = super::catalogs::read_catalog_full(&addon("retrobios"), serde_json::Map::new()).unwrap();
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    assert!(!entries.is_empty());
    let psx = &firmware["psx"];
    let scph = psx.iter().find(|f| f.name.eq_ignore_ascii_case("scph5501.bin")).expect("scph5501.bin");
    assert_eq!(scph.size, 524_288);
    assert_eq!(scph.md5.as_deref(), Some("490f666e1afb15b7362b406ed1cea246"));
    for console in ["ps2", "saturn", "dc", "gba", "segacd", "neo-geo-cd", "amiga"] {
        assert!(firmware.get(console).is_some_and(|f| !f.is_empty()), "no known {console} dumps");
    }
    // Places are only for real dumps, never block a game, and never land outside a folder placeholder.
    for e in &entries {
        for b in &e.bios {
            assert!(b.optional && b.verified && !b.known.is_empty() && !b.place.is_empty(), "{}: {}", e.id, b.name);
            assert!(b.place.keys().all(|p| p != "android"), "{}: Android apps' folders are private", e.id);
        }
    }
}

fn scoop() -> Vec<Manifest> {
    let bucket: Value = serde_json::from_str(include_str!("testdata/scoop-bucket.json")).unwrap();
    read_catalog(&addon("scoop-emulators"), responses(json!({ "bucket": bucket }))).unwrap().0
}

fn obtainium() -> Vec<Manifest> {
    let pack: Value = serde_json::from_str(include_str!("testdata/obtainium-pack.json")).unwrap();
    read_catalog(&addon("obtainium-emulators"), responses(json!({ "pack": pack }))).unwrap().0
}

#[test]
fn obtainium_reads_split_source_files_and_object_settings() {
    let pack = json!({
        "Obtainium-Emulation-Pack-main/src/apps/aps3e.json": {
            "id": "aenu.aps3e", "url": "https://github.com/aenu1/aps3e",
            "name": "aPS3e", "categories": ["Emulator"], "overrideSource": "GitHub",
            "additionalSettings": { "about": "PlayStation 3 emulator", "apkFilterRegEx": "arm64.*apk$" }
        },
        "Obtainium-Emulation-Pack-main/src/settings.json": { "groupBy": "category" },
        "Obtainium-Emulation-Pack-main/tests/fixture.json": {
            "id": "example.fixture", "categories": ["Emulator"]
        }
    });
    let (entries, report) = read_catalog(&addon("obtainium-emulators"), responses(json!({ "pack": pack }))).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(report.skipped, 0);
    let entry = &entries[0];
    assert_eq!(entry.source.repo, "aenu1/aps3e");
    assert_eq!(entry.systems, ["ps3"]);
    let build = entry.build_for("android").unwrap();
    assert_eq!(build.android.as_ref().unwrap().package, "aenu.aps3e");
}

#[test]
fn scoop_lists_windows_emulators_by_their_own_repository() {
    let entries = scoop();
    let ids: Vec<_> = entries.iter().map(|e| e.source_id.as_str()).collect();
    // Preview twins and system software are left out.
    assert!(!ids.contains(&"duckstation-preview") && !ids.contains(&"ps3-system-software"), "{ids:?}");
    // The project's repository, not the one its Windows builds are published from.
    assert_eq!(find(&entries, "rpcs3").source.repo, "RPCS3/rpcs3");
    assert_eq!(find(&entries, "vita3k").source.repo, "Vita3K/Vita3K");
    assert_eq!(find(&entries, "retroarch").source.repo, "libretro/RetroArch");
    assert_eq!(find(&entries, "dolphin").source.repo, "dolphin-emu/dolphin");
    let eden = find(&entries, "eden");
    assert_eq!((eden.source.repo.as_str(), eden.source.forge.as_deref()), ("eden-emu/eden", Some("git.eden-emu.dev")));
    let rpcs3 = find(&entries, "rpcs3");
    assert_eq!(rpcs3.kind, Kind::Emulator);
    assert_eq!(rpcs3.name, "RPCS3");
    assert_eq!(rpcs3.build_for("windows-x86_64").unwrap().executable.as_deref(), Some("rpcs3.exe"));
    assert!(rpcs3.support("windows-x86_64").install);
    // A download Scoop renames to unpack it is listed but not installable.
    assert!(!find(&entries, "mame").support("windows-x86_64").install);
}

#[test]
fn scoop_releases_give_the_checked_windows_file() {
    let pkg = addon("scoop-emulators");
    let spec = pkg.manifest.releases.as_ref().unwrap();
    let script = String::from_utf8(pkg.files[&spec.script].clone()).unwrap();
    let bucket: Value = serde_json::from_str(include_str!("testdata/scoop-bucket.json")).unwrap();
    let manifest = bucket["scoop-emulators-master/bucket/rpcs3.json"].clone();
    let list = releases::from_script(super::script::call(&script, "releases", vec![manifest, json!({}), json!({})]).unwrap()).unwrap();
    assert_eq!(list.len(), 1);
    let entries = scoop();
    let d = releases::pick(find(&entries, "rpcs3"), &list[0], "windows-x86_64").unwrap();
    assert!(d.url.starts_with("https://github.com/RPCS3/rpcs3-binaries-win/releases/download/"), "{}", d.url);
    assert!(d.file.ends_with("_win64_msvc.7z"), "{}", d.file);
    assert_eq!(d.digest.unwrap().len(), 7 + 64);
    // Off GitHub too: RetroArch comes from libretro's own server.
    let ra = bucket["scoop-emulators-master/bucket/retroarch.json"].clone();
    let list = releases::from_script(super::script::call(&script, "releases", vec![ra, json!({}), json!({})]).unwrap()).unwrap();
    assert!(list[0].assets[0].url.starts_with("https://buildbot.libretro.com/"));
}

#[test]
fn obtainium_lists_android_emulators_from_github() {
    let entries = obtainium();
    let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
    // Streaming, PC emulation, track-only items and nightly twins are left out.
    for gone in ["Moonlight", "malisx2", "MelonDS Nightly", "Winlator", "RetroArch (AArch64)"] {
        assert!(!names.contains(&gone), "{gone} in {names:?}");
    }
    let aps3e = find(&entries, "aenu.aps3e");
    assert_eq!(aps3e.source.repo, "aenu1/aps3e");
    assert_eq!(aps3e.systems, ["ps3"], "the consoles come from the pack's description");
    let b = aps3e.build_for("android").unwrap();
    assert_eq!(b.android.as_ref().unwrap().package, "aenu.aps3e");
    assert_eq!(b.glob.as_deref(), Some("*.apk"));
    // The pack's APK filter picks the file.
    let azahar = find(&entries, "org.azahar_emu.azahar").build_for("android").unwrap();
    assert!(releases::matches(azahar, "azahar-2127.1-android-vanilla.apk"));
    assert!(!releases::matches(azahar, "azahar-2127.1-android-googleplay.apk"));
}

#[test]
fn obtainium_reads_download_pages_and_other_forges() {
    let entries = obtainium();
    // Eden publishes a JSON listing on its own site: addresses anywhere in it, version from it.
    let eden = find(&entries, "dev.eden.eden_emulator");
    assert_eq!(eden.source.repo, "");
    assert_eq!(eden.id, "android--dev.eden.eden_emulator");
    assert_eq!(eden.systems, ["switch"]);
    let page = eden.source.page.as_ref().expect("a page source");
    assert!(page.anywhere && page.version_from_page);
    let listing = r#"{"tag_name":"v0.0.4","assets":[{"browser_download_url":"https://github.com/eden-emu/releases/releases/download/v0.0.4/Eden-Android-v0.0.4-standard.apk"},{"browser_download_url":"https://github.com/eden-emu/releases/releases/download/v0.0.4/Eden-Android-v0.0.4-legacy.apk"}]}"#;
    let r = super::page::release_from(page, listing, &page.url).unwrap();
    assert_eq!(r.version, "0.0.4");
    let d = releases::pick(eden, &r, "android").unwrap();
    assert_eq!(d.file, "Eden-Android-v0.0.4-standard.apk");
    // Dolphin: a web page, two consoles in its description; Play!: a page reached through another.
    let dolphin = find(&entries, "org.dolphinemu.dolphinemu");
    assert_eq!(dolphin.systems, ["ngc", "wii"]);
    assert_eq!(dolphin.source.page.as_ref().unwrap().user_agent.as_deref(), Some("Obtainium/1.0"));
    let play = find(&entries, "com.virtualapplications.play");
    assert_eq!(play.source.page.as_ref().unwrap().follow.len(), 1);
    assert_eq!(play.systems, ["ps2"]);
    // Citron Neo lives on a Forgejo server, whose releases Romora reads like GitHub's.
    let citron = find(&entries, "org.citron.citron_emu");
    assert_eq!((citron.source.repo.as_str(), citron.source.forge.as_deref()), ("Citron-NEO/emulator", Some("git.mythrax-rs.org")));
}

#[test]
fn page_and_store_apps_join_their_project_by_android_app_id() {
    let ob = obtainium();
    let own = crate::catalog::tests::own_list();
    // Setup data that names Eden's repository and Pizza Boy's app id, as ES-DE's does.
    let profile = |v: Value| Manifest::from_addon(v, "es-de").unwrap();
    let setup = vec![
        profile(json!({ "id": "eden", "name": "Eden", "kind": "emulator", "source": { "repo": "eden-emu/eden", "forge": "git.eden-emu.dev" }, "systems": ["switch"],
            "builds": [{ "platform": "android", "android": { "package": "dev.eden.eden_emulator", "activity": "org.yuzu.yuzu_emu.activities.EmulationActivity" } }] })),
        profile(json!({ "id": "pb", "name": "Pizza Boy Gba", "kind": "emulator", "source": { "repo": "" }, "systems": ["gba"],
            "builds": [{ "platform": "android", "android": { "package": "it.dbtecno.pizzaboygba", "activity": ".MainActivity", "data": "", "extras": { "rom_uri": "{rom_uri}" } } }] })),
    ];
    let none = super::Firmware::new();
    let listed = [
        merge::Listed { addon: "obtainium-emulators", name: "Obtainium", entries: &ob, lists: true, firmware: &none },
        merge::Listed { addon: "romora", name: "Romora", entries: &own, lists: true, firmware: &none },
        merge::Listed { addon: "es-de", name: "ES-DE", entries: &setup, lists: false, firmware: &none },
    ];
    let all = merge::merge(&listed, &BTreeMap::new(), "android");
    let eden = all.iter().find(|m| m.name == "Eden").expect("Eden is listed");
    assert_eq!(eden.id, "git.eden-emu.dev--eden-emu--eden", "known by its repository");
    assert!(eden.build_for("android").unwrap().glob.is_some(), "Romora's own list picks its APK off the forge");
    assert_eq!(eden.build_for("android").unwrap().android.as_ref().unwrap().activity.as_deref(), Some("org.yuzu.yuzu_emu.activities.EmulationActivity"));
    let pb = all.iter().find(|m| m.id == "android--it.dbtecno.pizzaboygba").expect("Pizza Boy A is listed");
    let b = pb.build_for("android").unwrap();
    assert!(b.store.as_deref().is_some_and(|s| s.starts_with("https://play.google.com/")));
    assert_eq!(b.android.as_ref().unwrap().extras.get("rom_uri").map(String::as_str), Some("{rom_uri}"), "ES-DE says how to start it");
    assert!(pb.support("android").install);
    // The Store offers it: what it "downloads" is its store page.
    let d = tauri::async_runtime::block_on(releases::resolve(pb, "android", None, None)).unwrap();
    assert!(d.url.starts_with("https://play.google.com/"));
}

#[test]
fn romoras_own_list_has_only_apps_no_source_lists() {
    let own = crate::catalog::tests::own_list();
    let setup = crate::catalog::tests::profiles();
    let none = super::Firmware::new();
    let listed = [
        merge::Listed { addon: "romora", name: "Romora", entries: &own, lists: true, firmware: &none },
        merge::Listed { addon: "romora-setup", name: "Romora (setup)", entries: &setup, lists: false, firmware: &none },
    ];
    let all = merge::merge(&listed, &BTreeMap::new(), "windows-x86_64");
    for id in ["seleuco--mame4droid-current", "sourmesen--mesen2", "shadps4-emu--shadps4", "skylersaleh--skyemu", "stella-emu--stella", "trzy--supermodel", "strikerx3--ymir"] {
        let m = all.iter().find(|m| m.id == id).unwrap_or_else(|| panic!("{id} is not listed"));
        assert!(!m.systems.is_empty(), "{id}: the setup data gives its consoles");
    }
    // Each entry it lists downloads somewhere by itself (a file pattern, an address or a store
    // page). Dolphin is the exception: only its own site has its files, read by other Addons.
    let downloads = |b: &crate::catalog::Build| b.glob.is_some() || b.store.is_some() || b.url.is_some();
    let without: Vec<_> = own.iter().filter(|e| e.source.repo != "dolphin-emu/dolphin" && !e.builds.iter().any(downloads)).map(|e| e.source_id.clone()).collect();
    assert!(without.is_empty(), "{without:?}");
    // Ports only when no source lists them, and then with their games.
    assert!(own.iter().filter(|e| e.kind == Kind::Port).all(|e| !e.games.is_empty()));
    let shad = all.iter().find(|m| m.id == "shadps4-emu--shadps4").unwrap();
    assert_eq!(shad.build_for("windows-x86_64").unwrap().args.as_deref(), Some(&["-g".to_string(), "{rom}".to_string()][..]), "setup data fills in how to start it");
}

#[test]
fn native_switch_ports_show_up_on_android() {
    // The Obtainium pack files Peanuts Native among emulators, without consoles; the Romora
    // Addon's setup says it is a port with its games. Banana Native is listed by Romora itself.
    let ob = obtainium();
    let own = read_catalog(&addon("romora"), Map::new()).unwrap().0;
    let none = super::Firmware::new();
    let listed = [
        merge::Listed { addon: "romora", name: "Romora", entries: &own, lists: true, firmware: &none },
        merge::Listed { addon: "obtainium-emulators", name: "Obtainium", entries: &ob, lists: true, firmware: &none },
    ];
    let all = merge::merge(&listed, &BTreeMap::new(), "android");
    let peanuts = all.iter().find(|m| m.id == "igawa6--peanuts-native").expect("Peanuts Native is listed");
    assert_eq!(peanuts.kind, Kind::Port);
    assert_eq!(peanuts.addon, "romora", "Romora's own list has it (a must-work app)");
    assert!(peanuts.games.len() > 100);
    let launch = peanuts.build_for("android").unwrap();
    assert_eq!(launch.glob.as_deref(), Some("PeanutsNative-*.apk"));
    assert_eq!(launch.android.as_ref().unwrap().activity.as_deref(), Some("dev.peanuts.launch.LaunchActivity"));
    let banana = all.iter().find(|m| m.source_id == "banana-native").expect("Banana Native is listed");
    assert_eq!(banana.kind, Kind::Port);
    assert!(banana.games.iter().all(|g| g.platform == "switch-2"));
    assert!(banana.build_for("android").unwrap().glob.is_some());
}

#[test]
fn one_addon_can_list_projects_and_set_up_others() {
    // The Romora Addon as it ships: its own small list and setup for what others list, in one
    // catalog. Setup entries never show up on their own, and fill in its own listed ones.
    let all_entries = read_catalog(&addon("romora"), Map::new()).unwrap().0;
    let none = super::Firmware::new();
    let listed = [merge::Listed { addon: "romora", name: "Romora", entries: &all_entries, lists: true, firmware: &none }];
    let all = merge::merge(&listed, &BTreeMap::new(), "windows-x86_64");
    assert!(all.iter().all(|m| !m.setup_only), "setup alone never lists a project");
    assert!(!all.iter().any(|m| m.source_id == "flycast"), "Flycast is only set up here, other Addons list it");
    assert!(all.iter().any(|m| m.source_id == "duckstation"), "DuckStation is a must-work app, in its own list");
    let shad = all.iter().find(|m| m.id == "shadps4-emu--shadps4").expect("its own list has shadPS4");
    assert_eq!(shad.build_for("windows-x86_64").unwrap().args.as_deref(), Some(&["-g".to_string(), "{rom}".to_string()][..]), "its own setup fills in how to start it");
    assert!(!shad.systems.is_empty());
}

#[test]
fn sources_merge_by_repository_and_fill_in_integration() {
    let (rl, q) = (recomplauncher(), quiver());
    let (setup, launch) = (crate::catalog::tests::profiles(), es_de());
    let (sc, ob) = (scoop(), obtainium());
    let none = super::Firmware::new();
    let listed = [
        merge::Listed { addon: "quiver", name: "Quiver", entries: &q, lists: true, firmware: &none },
        merge::Listed { addon: "recomplauncher", name: "RecompLauncher", entries: &rl, lists: true, firmware: &none },
        merge::Listed { addon: "scoop-emulators", name: "Scoop Emulators", entries: &sc, lists: true, firmware: &none },
        merge::Listed { addon: "obtainium-emulators", name: "Obtainium Emulation Pack", entries: &ob, lists: true, firmware: &none },
        merge::Listed { addon: "romora", name: "Romora", entries: &setup, lists: false, firmware: &none },
        merge::Listed { addon: "es-de", name: "ES-DE", entries: &launch, lists: false, firmware: &none },
    ];
    let all = merge::merge(&listed, &BTreeMap::new(), "windows-x86_64");
    // Zelda 64: Recompiled is in both catalogs, under different ids and letter case: one entry.
    let zelda: Vec<_> = all.iter().filter(|m| m.id == "zelda64recomp--zelda64recomp").collect();
    assert_eq!(zelda.len(), 1);
    let zelda = zelda[0];
    let from: Vec<_> = zelda.sources.iter().map(|s| s.addon.as_str()).collect();
    assert_eq!(from.len(), 2, "{from:?}");
    // DuckStation from Quiver gets Romora's setup and ES-DE's launch; neither is a source.
    let duck = all.iter().find(|m| m.id == "stenzek--duckstation").unwrap();
    assert!(duck.setup.is_some());
    // The Obtainium pack's DuckStation (read off its download page) joins by its Android app id.
    assert_eq!(duck.sources.iter().map(|s| s.addon.as_str()).collect::<Vec<_>>(), ["quiver", "obtainium-emulators"]);
    // Emulators no port catalog lists come from the emulator lists, with the setup data filled in.
    let rpcs3 = all.iter().find(|m| m.id == "rpcs3--rpcs3").expect("RPCS3 is listed");
    assert_eq!(rpcs3.addon, "scoop-emulators");
    assert_eq!(rpcs3.systems, ["ps3"], "the setup data says which consoles it runs");
    let aps3e = all.iter().find(|m| m.id == "aenu1--aps3e").expect("aPS3e is listed");
    assert!(aps3e.build_for("android").unwrap().android.is_some());
    // An emulator no Addon says the consoles of can't be offered for any game.
    assert!(!all.iter().any(|m| m.id == "enaix--kirikiroid2-debloated"), "Kirikiroid2 runs no console Romora knows");
    // Setup data alone never lists anything.
    assert!(!all.iter().any(|m| m.id == "trzy--supermodel"), "Supermodel is only in the setup data here");

    // The player's choice of source decides where builds come from.
    let choices = BTreeMap::from([("zelda64recomp--zelda64recomp".to_string(), "recomplauncher".to_string())]);
    let chosen = merge::merge(&listed, &choices, "windows-x86_64");
    let zelda = chosen.iter().find(|m| m.id == "zelda64recomp--zelda64recomp").unwrap();
    assert_eq!(zelda.addon, "recomplauncher");
    assert_eq!(zelda.sources[0].addon, "recomplauncher", "the source in use comes first");
}

#[test]
fn a_failing_addon_fails_alone() {
    let mut pkg = addon("quiver");
    // A source that changed shape: the script throws, and only this Addon reports it.
    let err = read_catalog(&pkg, responses(json!({ "ports": 1, "emulators": [], "status": [] }))).unwrap_err();
    assert!(err.starts_with("script catalog"), "{err}");
    // A script that never ends is stopped.
    pkg.files.insert(pkg.manifest.catalog.as_ref().unwrap().script.clone().unwrap(), b"fn catalog(r, c) { loop {} }".to_vec());
    assert!(read_catalog(&pkg, Map::new()).is_err());
    // Entries that break the rules are skipped and counted, the rest load.
    pkg.files.insert(
        "catalog.rhai".into(),
        br#"fn catalog(r, c) { [#{ id: "ok", name: "Ok", kind: "emulator", systems: ["gba"], source: #{ repo: "a/ok" } }, #{ id: "bad", name: "Bad", kind: "port", source: #{ repo: "a/bad" } }, #{ id: "nope", name: "", kind: "port", source: #{ repo: "../x" } }] }"#.to_vec(),
    );
    let (entries, report) = read_catalog(&pkg, Map::new()).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(report.skipped, 2);
    assert_eq!(report.problems.len(), 2);
}

#[test]
fn addon_scripts_cannot_reach_out() {
    // No file, network or process access exists to call; modules and eval are refused.
    for src in [
        r#"fn catalog(r, c) { import "fs" as fs; [] }"#,
        r#"fn catalog(r, c) { eval("1"); [] }"#,
    ] {
        assert!(super::script::check(src).is_err(), "{src}");
    }
    let err = super::script::call(r#"fn catalog(r, c) { open_file("/etc/passwd") }"#, "catalog", vec![json!({}), json!({})]).unwrap_err();
    assert!(err.contains("open_file"), "{err}");
}

/// Runs every built-in Addon against its real source, as the app does, and reports what each
/// lists and what it skipped. Needs the network: `cargo test live_sources -- --ignored
/// --nocapture` (CI runs it daily; cloud containers can't reach the sources).
#[test]
#[ignore]
fn live_sources() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let cache = std::env::temp_dir().join(format!("romora-live-{}", std::process::id()));
    let mut lists = Vec::new();
    for pkg in package::bundled() {
        if pkg.manifest.catalog.is_none() {
            // A picture Addon: its first address for a well-known game must be a real picture.
            if let Some(covers) = super::pictures::Pictures::load(&pkg, super::manifest::Capability::Covers) {
                let game = |names: Value, title: Value| json!({ "console": "snes", "console_name": "Super Nintendo Entertainment System", "names": names, "title": title, "kind": "boxart" });
                let mut urls = covers.run("covers", game(json!(["Chrono Trigger (USA)"]), Value::Null));
                urls.extend(covers.run("covers", game(json!([]), json!("Chrono Trigger"))));
                assert!(!urls.is_empty(), "{}: no address for Chrono Trigger", pkg.manifest.id);
                // A searched source: its search must answer with pictures.
                let mut pictures = Vec::new();
                for url in urls {
                    if url.contains("#romora-cover=") {
                        let found = rt.block_on(covers.clone().resolve(&url)).unwrap_or_else(|e| panic!("{}: search failed: {e}", pkg.manifest.id));
                        println!("{}: search found {found:?}", pkg.manifest.id);
                        pictures.extend(found);
                    } else {
                        pictures.push(url);
                    }
                }
                let mut found = None;
                for url in &pictures {
                    let status = rt.block_on(async { crate::http::client().get(url).send().await.map(|r| r.status()) });
                    println!("{}: {url} -> {status:?}", pkg.manifest.id);
                    if status.is_ok_and(|s| s.is_success()) {
                        found = Some(url);
                        break;
                    }
                }
                assert!(found.is_some(), "{}: none of its addresses for Chrono Trigger answer", pkg.manifest.id);
            } else {
                println!("{}: pictures only, nothing to list", pkg.manifest.id);
            }
            continue;
        }
        let dir = cache.join(&pkg.manifest.id);
        std::fs::create_dir_all(&dir).unwrap();
        let (entries, firmware, report) = rt.block_on(super::run_catalog(&pkg, &dir)).unwrap_or_else(|e| panic!("{}: {e}", pkg.manifest.id));
        if !firmware.is_empty() {
            println!("{}: firmware for {} consoles, {} files", pkg.manifest.id, firmware.len(), firmware.values().map(Vec::len).sum::<usize>());
        }
        let installable = entries.iter().filter(|e| e.support("windows-x86_64").install || e.support("linux-x86_64").install).count();
        println!("{}: {} entries ({installable} installable on Windows or Linux), {} skipped", pkg.manifest.id, entries.len(), report.skipped);
        for p in report.problems.iter().take(5) {
            println!("  skipped: {p}");
        }
        // Every setup profile a source hands out must load, or its port fails to set up.
        let broken: Vec<String> = entries.iter().filter_map(|e| {
            let profile = e.profile.as_ref()?;
            serde_json::from_value::<crate::recomp::profile::Profile>(profile.clone()).err().map(|err| format!("{}: {err}", e.id))
        }).collect();
        assert!(broken.is_empty(), "{}: setup profiles Romora can't read: {broken:#?}", pkg.manifest.id);
        assert!(!entries.is_empty() || !firmware.is_empty(), "{} gave nothing", pkg.manifest.id);
        assert!(report.skipped * 10 <= entries.len() + report.skipped, "{} skipped over a tenth of its entries", pkg.manifest.id);
        lists.push((pkg.manifest.id.clone(), pkg.manifest.name.clone(), entries, firmware, pkg.manifest.lists()));
    }
    let listed: Vec<_> = lists.iter().map(|(id, name, e, f, l)| merge::Listed { addon: id, name, entries: e, lists: *l, firmware: f }).collect();
    let merged = merge::merge(&listed, &BTreeMap::new(), "windows-x86_64");
    let shared = merged.iter().filter(|m| m.sources.len() > 1).count();
    println!("merged: {} projects, {shared} listed by more than one Addon", merged.len());
    // Setup and launch data that no catalog lists the project of does nothing: report it, so
    // a repository the catalogs name differently can be fixed.
    for (id, _, entries, _, lists) in &lists {
        if *lists {
            continue;
        }
        let unused: Vec<&str> = entries.iter().filter(|e| !merged.iter().any(|m| m.source.key() == e.source.key() || m.source.old_keys().any(|k| k == e.source.key()))).map(|e| e.source.repo.as_str()).collect();
        println!("{id}: {} of {} entries attach to nothing listed: {}", unused.len(), entries.len(), unused.join(", "));
    }
    std::fs::remove_dir_all(cache).ok();
}


#[test]
fn every_addon_in_the_repository_is_a_directory_line() {
    // What Browse Addons shows for each folder: built-ins read as they are, broken ones with why.
    for pkg in package::bundled() {
        let text = std::fs::read_to_string(format!("{}/../addons/{}/addon.json", env!("CARGO_MANIFEST_DIR"), pkg.manifest.id)).unwrap();
        let line = super::listing(&format!("https://raw.githubusercontent.com/ensapra/romora/main/addons/{}/addon.json", pkg.manifest.id), &text);
        assert_eq!(line.id, pkg.manifest.id);
        assert!(line.problem.is_none(), "{}: {:?}", line.id, line.problem);
        assert_eq!(line.lists, pkg.manifest.lists());
    }
    let broken = super::listing("https://raw.githubusercontent.com/ensapra/romora/main/addons/oops/addon.json", "{");
    assert_eq!(broken.id, "oops");
    assert!(broken.problem.is_some());
}

#[test]
fn libretro_thumbnails_addon_points_at_box_art_and_title_screens() {
    let covers = super::pictures::load_for_test(&addon("libretro-thumbnails"), super::manifest::Capability::Covers);
    let urls = covers.run("covers", json!({ "console": "snes", "names": ["Chrono Trigger (USA)", "Tom & Jerry: Fists/Fury?"], "title": null, "kind": "boxart" }));
    assert_eq!(urls[..4], [
        "https://thumbnails.libretro.com/Nintendo%20-%20Super%20Nintendo%20Entertainment%20System/Named_Boxarts/Chrono%20Trigger%20(USA).png",
        "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Super_Nintendo_Entertainment_System/master/Named_Boxarts/Chrono%20Trigger%20(USA).png",
        "https://thumbnails.libretro.com/Nintendo%20-%20Super%20Nintendo%20Entertainment%20System/Named_Boxarts/Tom%20_%20Jerry_%20Fists_Fury_.png",
        "https://raw.githubusercontent.com/libretro-thumbnails/Nintendo_-_Super_Nintendo_Entertainment_System/master/Named_Boxarts/Tom%20_%20Jerry_%20Fists_Fury_.png",
    ]);
    // Not libretro's exact name: the game's own region comes before the others.
    let files = |name: &str| covers.run("covers", json!({ "console": "psx", "names": [name], "title": null, "kind": "boxart" })).into_iter()
        .filter(|u| u.starts_with("https://thumbnails.")).map(|u| u.rsplit('/').next().unwrap().replace("%20", " ").replace("%2C", ",")).collect::<Vec<_>>();
    assert_eq!(files("Ape Escape (Europe) (Rev 1)"), ["Ape Escape (Europe) (Rev 1).png", "Ape Escape (Europe).png", "Ape Escape (USA, Europe).png", "Ape Escape (Europe, Australia).png", "Ape Escape (World).png"]);
    assert_eq!(files("Ape Escape (J) [!]")[1], "Ape Escape (Japan).png");
    assert_eq!(files("Ape Escape (Germany)")[..2], ["Ape Escape (Germany).png", "Ape Escape (Europe).png"]);
    assert_eq!(files("Ape Escape (En,Fr) (Europe)")[1], "Ape Escape (Europe).png", "a language tag is not a region");
    assert_eq!(files("Ape Escape"), ["Ape Escape.png"], "no region to go by");
    let vita = covers.run("covers", json!({ "console": "psvita", "names": ["1001 Spikes (USA)"], "title": null, "kind": "boxart" }));
    assert!(vita[1].ends_with("/Sony_-_PlayStation_Vita/master/Named_Boxarts/1001%20Spikes%20(USA).png"), "{vita:?}");
    // A ported game known only by its title: dump names guessed, "The" moved to the end.
    let titles = covers.run("covers", json!({ "console": "n64", "names": [], "title": "The Legend of Zelda: Majora's Mask", "kind": "title" }));
    assert_eq!(titles.len(), 24, "two name forms, six regions, server and mirror");
    assert!(titles[0].ends_with("/Named_Titles/Legend%20of%20Zelda%2C%20The%20-%20Majora's%20Mask%20(USA).png"), "{}", titles[0]);
    assert_eq!(covers.run("covers", json!({ "console": "boxes", "names": ["x"], "kind": "boxart" })), Vec::<String>::new(), "unknown console");
}

#[test]
fn wikipedia_covers_addon_searches_then_picks_the_console_s_own_article() {
    let covers = super::pictures::load_for_test(&addon("wikipedia-covers"), super::manifest::Capability::Covers);
    let game = |console: &str, name: &str, title: &str| json!({ "console": console, "console_name": name, "names": [], "title": title, "kind": "boxart" });
    let ask = |g: Value| {
        let urls = covers.run("covers", g);
        assert_eq!(urls.len(), 1, "one search: {urls:?}");
        assert!(urls[0].starts_with("https://en.wikipedia.org/w/api.php?") && urls[0].contains("#romora-cover=wikipedia-covers&game="), "{}", urls[0]);
        urls[0].clone()
    };
    // One answer, three games: the 1998 game, its 2026 remake and the 3DS remake.
    let answer: Value = serde_json::from_str(include_str!("testdata/wikipedia-search.json")).unwrap();
    let first = |g| covers.pick(&ask(g), answer.clone()).first().cloned().unwrap_or_default();
    assert!(first(game("n64", "Nintendo 64", "The Legend of Zelda: Ocarina of Time")).contains("/The_Legend_of_Zelda_Ocarina_of_Time.jpg"));
    assert!(first(game("switch-2", "Nintendo Switch 2", "The Legend of Zelda: Ocarina of Time")).contains("/OcarinaofTime2026.jpeg"));
    assert!(first(game("3ds", "Nintendo 3DS", "Legend of Zelda, The - Ocarina of Time 3D (USA)")).contains("Ocarina_of_Time_3D_box_art.png"));
    // "Nintendo Switch" is not named by "Nintendo Switch 2": Wikipedia's order decides.
    assert!(first(game("switch", "Nintendo Switch", "The Legend of Zelda: Ocarina of Time")).contains("/OcarinaofTime2026.jpeg"));
    assert!(covers.pick(&ask(game("n64", "Nintendo 64", "Super Mario 64")), answer.clone()).is_empty(), "no article with that title");
    assert!(covers.pick(&ask(game("n64", "Nintendo 64", "Zelda")), json!({ "error": "busy" })).is_empty());
    // Only box art, and only for a title.
    let mut snap = game("n64", "Nintendo 64", "Zelda");
    snap["kind"] = "snap".into();
    assert!(covers.run("covers", snap).is_empty());
    assert!(covers.run("covers", json!({ "console": "n64", "console_name": "Nintendo 64", "names": ["Zelda (USA)"], "title": null, "kind": "boxart" })).is_empty());
}

#[test]
fn app_icons_addon_guesses_where_an_icon_is() {
    let icons = super::pictures::load_for_test(&addon("app-icons"), super::manifest::Capability::Icons);
    let app = |repo: &str, package: Value| json!({ "id": "x", "name": "X", "kind": "emulator", "repo": repo, "forge": "github.com", "android_package": package });
    assert_eq!(icons.run("icons", app("azahar-emu/azahar", json!("io.github.lime3ds.android"))), [
        "https://apt.izzysoft.de/fdroid/repo/io.github.lime3ds.android/en-US/icon.png",
        "https://f-droid.org/repo/io.github.lime3ds.android/en-US/icon.png",
        "https://github.com/azahar-emu.png?size=128",
    ]);
    for (o, r) in [("ppsspp", "ppsspp"), ("dolphin-emu", "dolphin"), ("RPCSX", "rpcsx-ui-android"), ("Vita3K", "Vita3K-builds"), ("ARMSX2", "ARMSX2"), ("melonDS-emu", "melonDS")] {
        assert_eq!(icons.run("icons", app(&format!("{o}/{r}"), Value::Null)).len(), 1, "{o}/{r}");
    }
    for (o, r) in [("aenu1", "aps3e"), ("skylersaleh", "SkyEmu"), ("rafaelvcaetano", "melonDS-android"), ("libretro", "RetroArch"), ("izzy2lost", "xemu")] {
        assert!(icons.run("icons", app(&format!("{o}/{r}"), Value::Null)).is_empty(), "{o}/{r} is a developer, not the project");
    }
    assert!(icons.run("icons", app("x/y", json!("bad/../package"))).is_empty(), "odd app ids are skipped");
    let mut port = app("ppsspp/ppsspp", Value::Null);
    port["kind"] = "port".into();
    assert!(icons.run("icons", port).is_empty(), "only emulators");
}

#[test]
fn defaults_start_as_the_setting_they_took_over() {
    let covers = addon("libretro-thumbnails").manifest;
    assert!(super::starts_on(&covers, &json!({})), "covers without RomM out of the box");
    let icons = addon("app-icons").manifest;
    assert!(super::starts_on(&icons, &json!({ "app_icons": true })));
    assert!(!super::starts_on(&icons, &json!({ "app_icons": false })));
    assert!(super::starts_on(&addon("quiver").manifest, &json!({})));
}

#[test]
fn an_addon_that_now_starts_on_is_switched_on_once() {
    let covers = addon("libretro-thumbnails").manifest;
    let mut prefs = super::Prefs { disabled: vec![covers.id.clone(), "quiver".into()], ..Default::default() };
    prefs.switch_on_once(&covers);
    prefs.switch_on_once(&addon("quiver").manifest);
    assert_eq!(prefs.disabled, ["quiver"], "only the Addon whose default changed");
    // The player switches it off again: that sticks.
    prefs.disabled.push(covers.id.clone());
    prefs.switch_on_once(&covers);
    assert!(prefs.disabled.contains(&covers.id));
}

#[test]
fn a_replacing_addon_takes_the_old_ones_place() {
    let mut prefs = super::Prefs { order: vec!["emulator-setup".into(), "es-de".into(), "quiver".into()], ..Default::default() };
    prefs.kind_order.insert("emulators".into(), vec!["quiver".into(), "romora-emulators".into()]);
    let replaces = addon("romora").manifest.replaces;
    for old in ["emulator-setup", "romora-emulators", "romora-profiles"] {
        assert!(replaces.contains(&old.to_string()), "the Romora Addon must retire {old}");
    }
    prefs.place("romora", &replaces);
    assert_eq!(prefs.order, ["romora", "emulator-setup", "es-de", "quiver"]);
    assert_eq!(prefs.kind_order["emulators"], ["quiver", "romora", "romora-emulators"]);
    let dir = std::env::temp_dir().join(format!("romora-retire-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("root/emulator-setup")).unwrap();
    for r in &replaces {
        super::retire(&dir.join("root"), &dir.join("cache"), &mut prefs, r);
    }
    assert!(!dir.join("root/emulator-setup").exists());
    assert_eq!(prefs.order, ["romora", "es-de", "quiver"]);
    assert_eq!(prefs.kind_order["emulators"], ["quiver", "romora"]);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn the_template_addon_works() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/addon-template");
    let pkg = package::from_file(&dir).expect("the template is a valid Addon");
    let list = json!([
        { "slug": "my-port", "title": "My Port", "repo": "someone/my-port", "zip": "MyPort-*-Windows.zip", "console": "Nintendo 64", "game": "Some Game" },
        { "slug": "broken" }
    ]);
    let (entries, _) = read_catalog(&pkg, responses(json!({ "list": list }))).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].games[0].platform, "n64");
    assert_eq!(entries[0].build_for("windows-x86_64").unwrap().glob.as_deref(), Some("MyPort-*-Windows.zip"));
}

#[test]
fn a_project_profile_is_read_from_its_own_repository() {
    let entries = recomplauncher();
    let mut m = find(&entries, "zelda64recomp").clone();
    assert_eq!(super::profiles::repo_profile_url(&m).as_deref(), Some("https://raw.githubusercontent.com/Zelda64Recomp/Zelda64Recomp/HEAD/recomplauncher.json"));
    m.source.repo = "../x/y".into();
    assert_eq!(super::profiles::repo_profile_url(&m), None);
    assert_eq!(
        super::profiles::repo_profile_url(find(&entries, "rekarina")).as_deref(),
        Some("https://git.rekarina.dev/api/v1/repos/rekarina/rekarina/raw/recomplauncher.json"),
        "Forgejo and Gitea"
    );
    assert_eq!(
        super::profiles::repo_profile_url(find(&entries, "engage-pc-recomp")).as_deref(),
        Some("https://gitlab.com/api/v4/projects/engage-pc-recomp%2Fengage-pc-recomp/repository/files/recomplauncher.json/raw?ref=HEAD")
    );
}

#[test]
fn an_upgraded_default_addon_reads_its_catalog_again() {
    let report = super::Report { refreshed_at: Some(1), ..super::Report::default() };
    assert_eq!(super::stale_if(report.clone(), false).refreshed_at, Some(1));
    assert_eq!(super::stale_if(report, true).refreshed_at, None);
}
