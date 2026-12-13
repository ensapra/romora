#!/usr/bin/env bash
# EXPERIMENTAL: on a running emulator, installs each app from apps/list.txt into Romora's app
# container, starts it, checks it draws its own screen, and lists the folders it made (where
# its saves will live). Apps without code for this emulator's processor type are skipped.
# Usage: android-container-apps.sh <romora-container.apk> <abi>
set -u
apk="$1"; abi="$2"
app=com.ensapra.romora.container
receiver="$app/dev.romora.app.ContainerTestReceiver"
files="/sdcard/Android/data/$app/files"
storage="$files/whitebox/storage/emulated/0"
mkdir -p out
summary=""

log() { adb logcat -d -s RomoraContainerTest:*; }
wait_for() { for _ in $(seq 1 "$2"); do log | grep -q "$1" && return 0; sleep 1; done; return 1; }
focus() { adb shell dumpsys window | grep -E "mCurrentFocus" | head -1; }
colors() { # <name>: distinct colours on screen
  adb exec-out screencap -p > "out/$1.png"
  python3 - "out/$1.png" <<'PY'
import sys, base64, io
from PIL import Image
a = Image.open(sys.argv[1]).convert("RGB"); w, h = a.size
px = list(a.resize((w // 4, h // 4)).getdata())
print(len(set(px)))
small = a.resize((w // 4, h // 4)); buf = io.BytesIO(); small.save(buf, "PNG", optimize=True)
print("PNG_B64=" + base64.b64encode(buf.getvalue()).decode(), file=sys.stderr)
PY
}

adb root >/dev/null 2>&1; sleep 3
adb install -r -g "$apk" || exit 1
adb shell monkey -p "$app" -c android.intent.category.LAUNCHER 1 >/dev/null
sleep 20
adb shell mkdir -p "$files"

while read -r -u 3 name path pkg abis; do
  [ -z "$name" ] && continue
  # Under ARM translation, only apps the x86_64 run can't cover (no x86_64 code) are tried.
  if [ "$abi" != x86_64 ] && echo ",$abis," | grep -q ",x86_64,"; then
    echo "::notice::$name has x86_64 code; the x86_64 run covers it."
    continue
  fi
  if [ "$abis" != none ] && ! echo ",$abis," | grep -q ",$abi,"; then
    echo "::notice::$name has no $abi code ($abis); skipped here."
    summary="$summary\n$name: skipped (only $abis)"
    # What the phone will meet: manifest flags and native libraries, for apps CI can't run.
    echo "::group::$name manifest (not run here)"
    aapt2="$(ls "$ANDROID_HOME"/build-tools/*/aapt2 | tail -1)"
    "$aapt2" dump badging "$path" 2>/dev/null | grep -E "^(package|sdkVersion|targetSdkVersion|launchable-activity|native-code|uses-feature)" || true
    "$aapt2" dump xmltree "$path" --file AndroidManifest.xml 2>/dev/null \
      | grep -E "E: (application|activity|meta-data|service|provider)|A: .*(name|extractNativeLibs|hasCode|appComponentFactory|zygotePreloadName|isolatedProcess|process|useEmbeddedDex|value)" | head -120 || true
    unzip -l "$path" | grep -E "lib/|\.dex$" | head -40 || true
    echo "::endgroup::"
    continue
  fi
  echo "::group::$name ($pkg)"
  adb logcat -c
  adb push "$path" "$files/guest.apk" >/dev/null
  adb shell am broadcast -n "$receiver" -a dev.romora.container.INSTALL --es path "$files/guest.apk" >/dev/null
  if ! wait_for "INSTALL\|FAILED" 240; then echo "no install result"; fi
  log | tail -3
  adb shell monkey -p "$app" -c android.intent.category.LAUNCHER 1 >/dev/null
  sleep 3
  adb logcat -c
  adb shell am broadcast -n "$receiver" -a dev.romora.container.START --es package "$pkg" >/dev/null
  front=no
  for _ in $(seq 1 60); do focus | grep -q "$pkg/" && { front=yes; break; }; sleep 0.5; done
  sleep 30
  focus
  focus | grep -q "$pkg/" || front=no
  c=$(colors "$name" 2> "out/$name.b64")
  echo "front=$front colors=$c"
  echo "Folders it made:"
  adb shell "find $storage/Android/data/$pkg -maxdepth 4 2>/dev/null" | head -40
  adb shell "su 0 find /data/user/0/$app -path '*$pkg*' -maxdepth 7 -type d 2>/dev/null || find /data/user/0/$app -path '*$pkg*' -maxdepth 7 -type d 2>/dev/null" | grep -v "/cache\|/code_cache\|/lib/" | head -40
  adb shell "find $storage -maxdepth 1 2>/dev/null" | head -20
  echo "Crashes:"
  adb logcat -d | grep -E "FATAL EXCEPTION|Fatal signal|UnsatisfiedLinkError|ANR in" -A4 | head -20
  echo "::endgroup::"
  echo "::group::$name screenshot (base64 PNG)"; cat "out/$name.b64"; echo "::endgroup::"
  # Window focus can stay on an earlier app's dead window, so the screen and the log decide.
  broke=$(adb logcat -d | grep -cE "FATAL EXCEPTION|Fatal signal|ANR in|isn't responding")
  verdict=fail; [ "${c:-0}" -ge 4 ] && [ "$broke" = 0 ] && verdict=ok
  summary="$summary\n$name: $verdict (front=$front colors=$c crashes=$broke)"
  adb shell input keyevent KEYCODE_HOME
  adb shell am force-stop "$app"; sleep 2
  adb shell monkey -p "$app" -c android.intent.category.LAUNCHER 1 >/dev/null
  sleep 8
done 3< apps/list.txt

echo "SUMMARY ($abi):"; echo -e "$summary"
