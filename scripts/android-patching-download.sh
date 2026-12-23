#!/usr/bin/env bash
# Downloads the Android apps scripts/android-patching-test.sh patches, each from the place its
# Addon entry names (tests/android-patching/required-apps.json lists them). Writes
# apps/<name>.apk and apps/list.txt ("<name> <apk> <package> <processor types>"). A download
# that fails is reported here and fails the test later, when its app is missing.
# Needs GH_TOKEN (gh) and the Android build tools (aapt).
set -u
mkdir -p apps
: > apps/list.txt
aapt=$(ls "$ANDROID_HOME"/build-tools/*/aapt | tail -1)

gh_apk() { # <name> <repo> <pattern> [tag]
  rm -rf "/tmp/dl-$1"; mkdir -p "/tmp/dl-$1"
  gh release download ${4:+"$4"} -R "$2" -p "$3" -D "/tmp/dl-$1" >/dev/null 2>&1 || return 1
  f=$(ls "/tmp/dl-$1"/* | head -1)
  [ -n "$f" ] && cp "$f" "apps/$1.apk"
}
url_apk() { # <name> <url>
  local headers
  headers=$(mktemp) || return 1
  if curl --fail-with-body -sSL --retry 3 --retry-all-errors --connect-timeout 15 --max-time 120 \
      --dump-header "$headers" -o "apps/$1.apk.part" "$2"; then
    rm -f "$headers"
    mv "apps/$1.apk.part" "apps/$1.apk"
    return 0
  fi
  mkdir -p out/patching
  # Keep a bounded public error response, excluding cookies and redirect URLs.
  python3 - "$1" "$headers" "apps/$1.apk.part" <<'PY' | tee "out/patching/download-$1.txt"
import pathlib, sys
print("APK download failed:", sys.argv[1])
headers = pathlib.Path(sys.argv[2]).read_text(errors="replace")
for line in headers.splitlines():
    if line.startswith("HTTP/") or line.partition(":")[0].lower() in {
        "content-type", "server", "retry-after", "cf-mitigated"
    }:
        print(line[:300])
body = pathlib.Path(sys.argv[3])
if body.exists() and any(t in headers.lower() for t in ("text/", "application/json")):
    print(body.read_bytes()[:2000].decode("utf-8", errors="replace"))
PY
  rm -f "$headers" "apps/$1.apk.part"
  return 1
}
pinned_apk() { # <name>; reproducible fixtures, without the release-list API
  local fixture url checksum
  fixture=$(python3 - "$1" <<'PY'
import json, sys
with open("tests/android-patching/pinned-apks.json") as source:
    fixture = json.load(source)[sys.argv[1]]
print(fixture["url"], fixture["sha256"], sep="\t")
PY
) || return 1
  IFS=$'\t' read -r url checksum <<< "$fixture"
  if [ -f "apps/$1.apk" ]; then
    if printf '%s  %s\n' "$checksum" "apps/$1.apk" | sha256sum --check; then
      echo "Using verified pinned fixture: $1"
      return 0
    fi
    rm -f "apps/$1.apk"
  fi
  url_apk "$1" "$url" || return 1
  printf '%s  %s\n' "$checksum" "apps/$1.apk" | sha256sum --check || return 1
}
# The newest link on a page matching a pattern.
page_link() { # <page> <pattern>
  curl -sfL --retry 3 -A "Obtainium/1.0" "$1" | grep -oE "$2" | sort -uV | tail -1
}
add() { # <name> <command...>
  name=$1; shift
  if "$@" && [ -s "apps/$name.apk" ]; then
    info=$("$aapt" dump badging "apps/$name.apk" 2>/dev/null)
    pkg=$(echo "$info" | sed -n "s/^package: name='\([^']*\)'.*/\1/p")
    act=$(echo "$info" | sed -n "s/^launchable-activity: name='\([^']*\)'.*/\1/p" | head -1)
    # Processor types with all of the app's native libraries (some APKs carry only a few
    # helper libraries for the others, as Cemu's x86_64 folder does).
    abis=$(unzip -Z1 "apps/$name.apk" | grep -oE '^lib/[^/]+/[^/]+\.so$' | cut -d/ -f2 | sort | uniq -c \
      | awk '{n[$2]=$1; if ($1>m) m=$1} END {for (a in n) if (n[a]==m) print a}' | sort | paste -sd, -)
    echo "APP $name package=$pkg activity=$act abis=${abis:-none} size=$(stat -c %s "apps/$name.apk")"
    echo "$name apps/$name.apk $pkg ${abis:-none}" >> apps/list.txt
  else
    echo "::warning::Could not download $name"
  fi
}

# Ports
add dusklight gh_apk dusklight TwilitRealm/dusklight '*android-arm64.apk'
add windwakerhd gh_apk windwakerhd ZeldaWWHDRecomp/ZeldaWWHDRecomp '*android-arm64.apk'
# Emulators
add skyemu gh_apk skyemu skylersaleh/SkyEmu 'SkyEmu-*-Android.apk'
add melonds gh_apk melonds rafaelvcaetano/melonDS-android 'app-gitHub-prod-release.apk'
add armsx2 gh_apk armsx2 ARMSX2/ARMSX2 'ARMSX2-*-a13-*.apk'
add armsx3 gh_apk armsx3 ARMSX2/ARMSX3 'ARMSX3-*-a13-*.apk'
add peanuts gh_apk peanuts igawa6/peanuts-native 'PeanutsNative-*.apk'
add cemu gh_apk cemu sapphirerhodonite/cemu '*.apk'
add vita3k gh_apk vita3k Vita3K/Vita3K 'android-latest.apk'
add eden pinned_apk eden
add banana pinned_apk banana
ra=$(page_link https://buildbot.libretro.com/stable/ '/stable/[0-9.]+/' | tr -d '/' | sed 's/stable//')
add retroarch url_apk retroarch "https://buildbot.libretro.com/stable/$ra/android/RetroArch.apk"
pp=$(page_link https://www.ppsspp.org/download/ 'https://www\.ppsspp\.org/files/[0-9_]+/ppsspp\.apk')
add ppsspp url_apk ppsspp "$pp"
# Stable hotfix tags include a letter suffix (for example 2609b).
dol=$(page_link https://dolphin-emu.org/download/ 'https://dl\.dolphin-emu\.org/releases/[0-9]+[a-z]*/dolphin-[0-9]+[a-z]*\.apk')
add dolphin url_apk dolphin "$dol"
echo "Downloaded:"; cat apps/list.txt
