#!/usr/bin/env bash
# EXPERIMENTAL: downloads the Android builds of the must-work emulators and ports, from the
# same places their Addon entries name, for scripts/android-container-apps.sh. Writes
# apps/<name>.apk and apps/list.txt ("<name> <apk>"), and prints each APK's package and
# processor types. A download that fails is reported and skipped.
# Needs GH_TOKEN (gh) and the Android build tools (aapt).
set -u
mkdir -p apps
: > apps/list.txt
aapt=$(ls "$ANDROID_HOME"/build-tools/*/aapt | tail -1)

gh_apk() { # <name> <repo> <pattern> [tag]
  rm -rf "/tmp/dl-$1"; mkdir -p "/tmp/dl-$1"
  gh release download ${4:+"$4"} -R "$2" -p "$3" -D "/tmp/dl-$1" >/dev/null 2>&1 || return 1
  f=$(ls "/tmp/dl-$1"/* | head -1)
  case "$f" in
    *.zip) unzip -q -o "$f" -d "/tmp/dl-$1/x" && f=$(find "/tmp/dl-$1/x" -name '*.apk' | head -1) ;;
  esac
  [ -n "$f" ] && cp "$f" "apps/$1.apk"
}
url_apk() { # <name> <url>
  curl -sfL --retry 3 -o "apps/$1.apk" "$2"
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
if [ "${ROMORA_APK_PATCH_TEST:-0}" = 1 ]; then
  add windwakerhd gh_apk windwakerhd ZeldaWWHDRecomp/ZeldaWWHDRecomp '*android-arm64.apk'
else
  add windwakerhd gh_apk windwakerhd ZeldaWWHDRecomp/ZeldaWWHDRecomp '*android-x86_64.apk'
fi
add ghostship gh_apk ghostship HarbourMasters/Ghostship '*-Android.zip'
# Emulators
add skyemu gh_apk skyemu skylersaleh/SkyEmu 'SkyEmu-*-Android.apk'
add azahar gh_apk azahar azahar-emu/azahar 'azahar-android-vanilla-*.apk'
add melonds gh_apk melonds rafaelvcaetano/melonDS-android 'app-gitHub-prod-release.apk'
add armsx2 gh_apk armsx2 ARMSX2/ARMSX2 'ARMSX2-*-a13-*.apk'
add armsx3 gh_apk armsx3 ARMSX2/ARMSX3 'ARMSX3-*-a13-*.apk'
add peanuts gh_apk peanuts igawa6/peanuts-native 'PeanutsNative-*.apk'
add cemu gh_apk cemu sapphirerhodonite/cemu '*.apk'
add vita3k gh_apk vita3k Vita3K/Vita3K 'android-latest.apk'
eden_tag=$(curl -sfL https://git.eden-emu.dev/api/v1/repos/eden-emu/eden/releases?limit=1 | python3 -c "import json,sys;print(json.load(sys.stdin)[0]['tag_name'])")
add eden url_apk eden "https://git.eden-emu.dev/eden-emu/eden/releases/download/$eden_tag/Eden-Android-$eden_tag-standard.apk"
banana=$(curl -sfL "https://git.eden-emu.dev/api/v1/repos/Wick3dPhant0m/BananaNative/releases?limit=1" | python3 -c "import json,sys;r=json.load(sys.stdin)[0];print(next(a['browser_download_url'] for a in r['assets'] if a['name'].endswith('.apk')))")
add banana url_apk banana "$banana"
add duckstation url_apk duckstation https://duckstation-mirror.rmacias.workers.dev/duckstation-android.apk
ra=$(page_link https://buildbot.libretro.com/stable/ '/stable/[0-9.]+/' | tr -d '/' | sed 's/stable//')
add retroarch url_apk retroarch "https://buildbot.libretro.com/stable/$ra/android/RetroArch.apk"
pp=$(page_link https://www.ppsspp.org/download/ 'https://www\.ppsspp\.org/files/[0-9_]+/ppsspp\.apk')
add ppsspp url_apk ppsspp "$pp"
# Stable hotfix tags include a letter suffix (for example 2609b).
dol=$(page_link https://dolphin-emu.org/download/ 'https://dl\.dolphin-emu\.org/releases/[0-9]+[a-z]*/dolphin-[0-9]+[a-z]*\.apk')
add dolphin url_apk dolphin "$dol"
echo "Downloaded:"; cat apps/list.txt
