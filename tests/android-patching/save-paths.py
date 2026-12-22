"""Use production Addon paths for the required apps, on disposable test installs only."""
import json

entries = json.load(open("addons/romora/entries.json"))
required = json.load(open("tests/android-patching/required-apps.json"))
downloads = {row.split()[0]: row.split() for row in open("apps/list.txt") if row.strip()}
for name, entry_id in required.items():
    if name not in downloads:
        raise SystemExit(f"Required APK missing: {name}")
    rows = [s for e in entries if e["id"] == entry_id for s in e.get("saves", []) if s["platform"] == "android"]
    private = next((s for s in rows if s["path"].startswith(("{app_files}", "{app_data}"))), None)
    if private:
        path = private["path"].replace("{app_files}", "files").replace("{app_data}", "data").replace("{disc_region}", "USA").replace("*", "0000000000000000")
    else:
        assert any(s["path"].startswith("{shared}/retroarch/saves") for s in rows), entry_id
        # RetroArch uses the existing shared-storage route, tested by the Rust save bridge.
        # Exercise its injected provider too, without changing its storage configuration.
        path = "files/romora-provider-test"
    _, apk, package, abi = downloads[name]
    print("\t".join([name, apk, package, path + "/romora-provider-test.bin"]))
