#!/usr/bin/env python3
"""Builds addons/retrobios/data.json from a checkout of retrobios (https://github.com/Abdess/retrobios).

retrobios' metadata (database.json, platforms/, emulators/) is MIT. Its BIOS files are not
covered by that licence, and this script never reads, copies or links to them: it takes only
names, sizes, MD5s and where emulators look for files.

The Addon gives Romora two things:
- `firmware`: known good dumps per console (RomM slug), so a BIOS is recognised by checksum.
- `entries`: BIOS rules for emulators Romora's own Addon (addons/romora) has none for, with the
  exact place retrobios found in the emulator's source. Every rule is optional (a game never
  waits on it) and `verified` (only a dump with one of its checksums is copied), so a file only
  ever lands under the name and folder that emulator reads it from.

Usage (needs Python 3.9+ and PyYAML; the checkout needs no BIOS files):
  git clone --filter=blob:none --no-checkout https://github.com/Abdess/retrobios /tmp/retrobios
  git -C /tmp/retrobios checkout <commit> -- LICENSE database.json platforms emulators
  python3 addons/retrobios/tools/build.py /tmp/retrobios
  node scripts/addon-files.mjs addons/retrobios
"""

import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / "addons" / "retrobios" / "data.json"
# Emulators whose BIOS places Romora's own Addon already sets: retrobios fills in the rest.
EMULATOR_SETUP = ROOT / "addons" / "romora" / "entries.json"
PLATFORMS_RS = ROOT / "src-tauri" / "src" / "platforms"

# retrobios console ids the name lookup would read wrongly ("ibm-ps1" is IBM's PS/1, not a
# PlayStation), or that are not one console.
NOT_CONSOLES = {"ibm-ps1", "ibm-pc", "game", "arm", "mips", "mips64", "m68k", "aarch64", "alpha"}

# Romora platform ids per retrobios OS key. Android is left out: an app cannot write into
# another app's private folder there.
PLATFORMS = {"windows": ["windows-x86_64"], "linux": ["linux-x86_64", "linux-aarch64"], "macos": ["macos"]}

# Where an emulator keeps its files, as retrobios writes it, to a Romora placeholder path. Only
# exact forms; anything else (working directory, a folder picked at first launch) gets no place.
# On Linux the XDG variable is usually unset, so the "else" folder is the real one.
ROOT_FORMS = [
    (re.compile(r"^<folder of [^>]+>(/.*)?$"), lambda m: "{program_dir}" + (m.group(1) or "")),
    (re.compile(r"^%APPDATA%(/.*)$"), lambda m: "{app_data}" + m.group(1)),
    (re.compile(r"^%LOCALAPPDATA%(/.*)$"), lambda m: "{local_app_data}" + m.group(1)),
    (re.compile(r"^\$XDG_(?:CONFIG|DATA)_HOME/[^,]+, else ~(/[^,]+)$"), lambda m: "{home}" + m.group(1)),
    (re.compile(r"^~(/[^,<>$%]+)$"), lambda m: "{home}" + m.group(1)),
]


def squash(name):
    return "".join(c for c in name.lower() if c.isalnum())


def rust_pairs(text, table):
    body = re.search(r"const %s: &\[\(&str, &str\)\] = &\[(.*?)\n\];" % table, text, re.S)
    return re.findall(r'\("([^"]*)", "([^"]*)"\)', body.group(1)) if body else []


def console_lookup():
    """Romora's console-name lookup (src-tauri/src/platforms), read from its own tables."""
    data = (PLATFORMS_RS / "romm_data.rs").read_text()
    platforms, aliases = rust_pairs(data, "PLATFORMS"), rust_pairs(data, "ALIASES")
    extra = rust_pairs((PLATFORMS_RS / "mod.rs").read_text(), "EXTRA_ALIASES")
    names = {}
    for slug, _ in platforms:
        names[slug] = slug
    for alias, slug in aliases + extra:
        names.setdefault(alias, slug)
    for key, slug in [(squash(s), s) for s, _ in platforms] + [(squash(a), s) for a, s in aliases + extra] + [(squash(n), s) for s, n in platforms]:
        names.setdefault(key, slug)

    def canonical(name):
        low = name.strip().lower()
        return names.get(low) or names.get(low.replace(" ", "-").replace("_", "-")) or names.get(squash(low))

    def slug(system):
        """retrobios ids are often maker-console ("sony-playstation"); try the console alone too."""
        if not system or system in NOT_CONSOLES:
            return None
        found = canonical(system)
        if not found and "-" in system:
            found = canonical(system.split("-", 1)[1])
        return found

    return slug


def as_list(v):
    return v if isinstance(v, list) else [v] if v else []


def dumps_of(f, db):
    """(MD5, size) of each dump a file entry accepts: its own MD5s, else the collection's files
    with its SHA-1s or CRC32s. The size is the collection's when it has the file."""
    sizes = [s for s in as_list(f.get("size")) if isinstance(s, int)]
    own = [h.lower() for h in map(str, as_list(f.get("md5"))) if re.fullmatch(r"[0-9a-fA-F]{32}", h)]
    found = [db["md5"][h] for h in own if h in db["md5"]]
    found += [db["sha1"][h.lower()] for h in map(str, as_list(f.get("sha1"))) if h.lower() in db["sha1"]]
    if not own:
        found += [d for h in map(str, as_list(f.get("crc32"))) for d in db["crc32"].get(h.lower().zfill(8), []) if not sizes or d["size"] in sizes]
    out = {d["md5"]: d["size"] for d in found}
    for h in own:
        out.setdefault(h, sizes[0] if len(sizes) == 1 else 0)
    return sorted(out.items())


def plain_name(name):
    name = str(name).replace("\\", "/").rsplit("/", 1)[-1]
    return name if name and name != ".." and len(name) <= 200 else None


def github_repo(url):
    m = re.match(r"https://github\.com/([^/]+)/([^/#?]+)", str(url or ""))
    return f"{m.group(1)}/{m.group(2).removesuffix('.git')}" if m else None


def first_url(v):
    return v.get("standalone") or next(iter(v.values()), None) if isinstance(v, dict) else v


def place_root(data_root):
    path = data_root.get("path") if isinstance(data_root, dict) else data_root
    for form, to in ROOT_FORMS:
        m = form.match(str(path or "").strip())
        if m:
            return to(m).rstrip("/")
    return None


def main(src):
    src = Path(src)
    commit = subprocess.run(["git", "-C", str(src), "rev-parse", "HEAD"], capture_output=True, text=True, check=True).stdout.strip()
    slug = console_lookup()
    files = json.loads((src / "database.json").read_text())["files"]
    db = {"sha1": {k.lower(): v for k, v in files.items()}, "md5": {v["md5"]: v for v in files.values()}, "crc32": defaultdict(list)}
    for v in files.values():
        db["crc32"][v["crc32"].lower()].append(v)

    firmware = defaultdict(dict)  # console -> lowercase name -> {name, size, md5}

    def know(console, name, size, md5):
        name = plain_name(name)
        if not console or not name or not md5:
            return
        firmware[console].setdefault(f"{name.lower()}:{md5}", {"name": name, "size": size, "md5": md5})

    # Known dumps from every setup's list (RetroArch, Batocera, RomM, ...).
    for path in sorted((src / "platforms").glob("*.yml")):
        if path.name.startswith("_"):
            continue
        for system, spec in ((yaml.safe_load(path.read_text()) or {}).get("systems") or {}).items():
            for f in (spec or {}).get("files") or []:
                for md5, size in dumps_of(f, db):
                    know(slug(system), f.get("name"), size, md5)

    setup = {e["source"]["repo"].lower(): e for e in json.loads(EMULATOR_SETUP.read_text()) if e["source"].get("repo")}
    by_name = {r.split("/")[1].lower(): r for r in setup}
    entries = {}
    for path in sorted((src / "emulators").glob("*.yml")):
        y = yaml.safe_load(path.read_text()) or {}
        systems = {slug(s) for s in y.get("systems") or []} - {None}
        rules = []
        # The emulator's own repository: the one named like it (Amiberry's source, not the WinUAE
        # it comes from), else upstream (Dolphin, not libretro's fork), else source.
        repos = [r for r in (github_repo(first_url(y.get(k))) for k in ("upstream", "source")) if r]
        own = [r for r in repos if squash(path.stem.split("-")[0]) in squash(r.split("/")[1])]
        repo = (own or repos or [None])[0]
        # The Romora Addon's spelling of the repository (renamed projects keep their old owner there).
        if repo and repo.lower() not in setup and repo.split("/")[1].lower() in by_name:
            repo = setup[by_name[repo.split("/")[1].lower()]]["source"]["repo"]
        hand_made = repo and (setup.get(repo.lower(), {}).get("bios") or setup.get(repo.lower(), {}).get("setup"))
        roots = {p: place_root(r) for p, r in (y.get("data_root") or {}).items() if p in PLATFORMS}
        for f in y.get("files") or []:
            if not isinstance(f, dict) or f.get("category") == "game_data" or f.get("bundled") is True:
                continue
            console = slug(f["system"]) if f.get("system") else (next(iter(systems)) if len(systems) == 1 else None)
            dumps = dumps_of(f, db)
            for md5, size in dumps:
                know(console, f.get("name"), size, md5)
            # A place needs the exact file retrobios saw the standalone emulator read.
            rel, name = f.get("standalone_path"), plain_name(f.get("name"))
            # Only real dumps (a checksum to check against), never config or save files.
            if hand_made or not repo or not console or not rel or not name or not dumps or ".." in str(rel) or f.get("mode") == "libretro":
                continue
            place = {pid: f"{root}/{str(rel).lstrip('/')}" for p, root in roots.items() if root for pid in PLATFORMS[p]}
            if not place:
                continue
            rules.append({
                "system": console,
                "name": f.get("description") or name,
                "files": [name] + [a for a in map(plain_name, as_list(f.get("aliases"))) if a],
                "optional": True,
                "verified": True,
                "place": place,
                "known": [{"name": name, "size": size, "md5": md5} for md5, size in dumps],
            })
        if rules and repo:
            e = entries.setdefault(repo.lower(), {"id": repo.split("/")[1].lower(), "name": y.get("emulator") or repo, "kind": "emulator", "source": {"repo": repo}, "bios": []})
            seen = {(b["system"], b["files"][0].lower()) for b in e["bios"]}
            e["bios"] += [r for r in rules if (r["system"], r["files"][0].lower()) not in seen]

    data = {
        "retrobios": {"repo": "Abdess/retrobios", "commit": commit, "license": "MIT (metadata only)"},
        "entries": sorted(entries.values(), key=lambda e: e["id"]),
        "firmware": {c: sorted(v.values(), key=lambda f: (f["name"].lower(), f["md5"])) for c, v in sorted(firmware.items())},
    }
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(data, indent=1, ensure_ascii=False) + "\n")
    n = sum(map(len, data["firmware"].values()))
    print(f"{OUT.relative_to(ROOT)}: {len(data['firmware'])} consoles, {n} known dumps, {len(entries)} emulators with BIOS places (retrobios {commit[:7]})")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: python3 addons/retrobios/tools/build.py <retrobios checkout>")
    main(sys.argv[1])
