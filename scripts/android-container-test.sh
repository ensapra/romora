#!/usr/bin/env bash
# EXPERIMENTAL: on a running emulator, installs the container build of Romora, installs an
# emulator APK into its app container and plays a game in it the way Romora's Play does:
#   1. start the emulator on its own and check it draws its screen (and how long it takes)
#   2. open a homebrew test ROM through a content:// link and check the game draws
#   3. check the game's save file appears inside the container, where Romora can sync it
# Used by .github/workflows/android-container-test.yml.
# Usage: android-container-test.sh <romora-container.apk> <guest.apk> <guest package> <rom> <rom activity>
set -u
apk="$1"; guest="$2"; guest_pkg="$3"; rom="$4"; rom_activity="$5"
app=com.ensapra.romora
receiver="$app/dev.romora.app.ContainerTestReceiver"
files="/sdcard/Android/data/$app/files"
# What apps inside the container see as /storage/emulated/0.
storage="$files/whitebox/storage/emulated/0"
mkdir -p out
fail=0

log() { adb logcat -d -s RomoraContainerTest:*; }
wait_for() { # <pattern> <seconds>
  for _ in $(seq 1 "$2"); do log | grep -q "$1" && return 0; sleep 1; done
  return 1
}
now_ms() { date +%s%3N; }
# Screenshot: how much is drawn, how much changes between two shots, and a small copy for the log.
shot() { # <name>
  adb exec-out screencap -p > "out/$1.png"
  sleep 1
  adb exec-out screencap -p > "out/$1-b.png"
  python3 - "out/$1.png" "out/$1-b.png" <<'PY'
import sys, base64, io
from PIL import Image, ImageChops
a = Image.open(sys.argv[1]).convert("RGB"); b = Image.open(sys.argv[2]).convert("RGB")
w, h = a.size
px = list(a.resize((w // 4, h // 4)).get_flattened_data()) if hasattr(a, 'get_flattened_data') else list(a.resize((w // 4, h // 4)).getdata())
lit = sum(1 for r, g, bl in px if max(r, g, bl) > 40) / len(px)
colors = len(set(px))
diff = ImageChops.difference(a, b).getbbox() is not None
print(f"LIT={lit:.3f} COLORS={colors} MOVING={diff}")
small = a.resize((w // 3, h // 3))
buf = io.BytesIO(); small.save(buf, "PNG", optimize=True)
print("PNG_B64=" + base64.b64encode(buf.getvalue()).decode())
PY
}
focus() { adb shell dumpsys window | grep -E "mCurrentFocus" | head -1; }
dump_logs() { # <title>
  adb shell ps -A -o PID,NAME > out/ps.txt
  adb logcat -d > out/logcat.txt
  pids=$(awk -v a="$app" -v g="$guest_pkg" 'index($2, a) == 1 || index($2, g) == 1 { print $1 }' out/ps.txt | paste -sd'|')
  echo "::group::$1: log of the container ($pids)"
  grep -E "^[0-9-]+ [0-9:.]+ +($pids) |ActivityTaskManager: (START|Displayed)|FATAL|Fatal signal|DEBUG   :" out/logcat.txt \
    | grep -vE "CrashMonitor|SystemCallProvider|RustStdoutStderr|TransactionThrottler|libOpenSLES|HookManager: hook|AudioTrack|PlayerBase" | head -200
  echo "::endgroup::"
}
check_screen() { # <name> <what>
  out=$(shot "$1")
  echo "$out" | grep LIT
  echo "::group::$1 screenshot (base64 PNG)"; echo "$out" | grep PNG_B64; echo "::endgroup::"
  echo "$out" | grep PNG_B64 | sed 's/^PNG_B64=//' > "out/$1.b64"
  colors=$(echo "$out" | sed -n 's/.*COLORS=\([0-9]*\).*/\1/p')
  if [ "${colors:-0}" -lt 4 ]; then echo "::error::$2: the screen is blank."; fail=1; fi
}

# -g grants runtime permissions up front, so no permission dialog covers the screen.
adb install -r -g "$apk" || exit 1
adb logcat -c
adb shell monkey -p "$app" -c android.intent.category.LAUNCHER 1 >/dev/null
sleep 20

adb shell mkdir -p "$files"
adb push "$guest" "$files/guest.apk" >/dev/null || exit 1
adb shell am broadcast -n "$receiver" -a dev.romora.container.INSTALL --es path "$files/guest.apk" >/dev/null
wait_for "INSTALL\|FAILED" 180 || { echo "::warning::No install result after 3 minutes."; dump_logs "0-install"; }
log

# 1. The emulator on its own, with Romora in front as when a player presses Play.
adb shell monkey -p "$app" -c android.intent.category.LAUNCHER 1 >/dev/null
sleep 5
adb logcat -c
t0=$(now_ms)
adb shell am broadcast -n "$receiver" -a dev.romora.container.START --es package "$guest_pkg" >/dev/null
for _ in $(seq 1 60); do focus | grep -q "$guest_pkg/" && break; sleep 0.5; done
t1=$(now_ms)
echo "START_TO_FOCUS_MS=$((t1 - t0))"
sleep 10
focus
focus | grep -q "$guest_pkg/" || { echo "::error::$guest_pkg is not in focus after start."; fail=1; }
check_screen "1-app" "$guest_pkg on its own"
dump_logs "1-app"

# 2. A game, through a content:// link as Play sends it.
adb shell am force-stop "$app"
sleep 2
adb shell monkey -p "$app" -c android.intent.category.LAUNCHER 1 >/dev/null
sleep 8
romdir="$files/games/gba"
adb shell mkdir -p "$romdir"
adb push "$rom" "$romdir/" >/dev/null || exit 1
name=$(basename "$rom")
adb logcat -c
t0=$(now_ms)
adb shell am broadcast -n "$receiver" -a dev.romora.container.START --es package "$guest_pkg" \
  --es action android.intent.action.VIEW --es activity "$rom_activity" --es rom "$romdir/$name" >/dev/null
for _ in $(seq 1 60); do focus | grep -q "$guest_pkg/" && break; sleep 0.5; done
t1=$(now_ms)
echo "GAME_START_TO_FOCUS_MS=$((t1 - t0))"
sleep 15
focus
echo "::group::2-game: the activity's intent and the app's own messages"
adb shell dumpsys activity activities | grep -E "Intent \{|dat=|ProxyActivity" | head -12
grep -E "SkyEmu|FilePicker|getFileName|loadURI|content://" out/logcat.txt 2>/dev/null | head -40
adb logcat -d | grep -E " (SkyEmu|FilePicker|System.err)[ :]|loadURI|getFileName|Selected file|Copied file|ContentProvider|FileProvider|Permission Denial" | grep -v AiAiEcho | head -60
echo "::endgroup::"
check_screen "2-game" "the game"
dump_logs "2-game"

# 3. The save. GBA emulators write <rom name>.sav; it must be inside the container's folders.
# Leaving the game (as a player does to return to Romora) makes the emulator write it out.
adb shell input keyevent KEYCODE_HOME
sleep 8
echo "::group::Files the game left in the container"
adb shell "find $files/whitebox -newer $romdir/$name -type f 2>/dev/null" | grep -v "/cache/" | head -50
echo "::endgroup::"
save=$(adb shell "find $files/whitebox -name '${name%.*}*.sav' 2>/dev/null" | tr -d '\r' | head -1)
if [ -n "$save" ]; then echo "SAVE=$save"; else echo "::error::No save file from the game in the container."; fail=1; fi
# Up: the save is in the app's own folder ({app_files}), where Romora collects it after the game.
own="$storage/Android/data/$guest_pkg/files/${name%.*}.sav"
if [ "$save" != "$own" ]; then echo "::error::The game saved to $save, not to its own folder ($own) where Romora collects it."; fail=1; fi
# Down: Romora puts a synced save in that same place before the game, and the game reads it.
# A different save (here one filled with 0xAA) must change what the test ROM shows.
adb shell am force-stop "$app"; sleep 2
head -c 32768 /dev/zero | tr '\0' '\252' > out/other.sav
adb push out/other.sav "$own" >/dev/null
adb shell monkey -p "$app" -c android.intent.category.LAUNCHER 1 >/dev/null
sleep 8
adb shell am broadcast -n "$receiver" -a dev.romora.container.START --es package "$guest_pkg" \
  --es action android.intent.action.VIEW --es activity "$rom_activity" --es rom "$romdir/$name" >/dev/null
sleep 20
check_screen "3-other-save" "the game with another save"
if cmp -s "out/2-game.b64" "out/3-other-save.b64"; then echo "::error::The game looked the same with another save in place: it did not read the save Romora put there."; fail=1
else echo "SAVE_BOTH_WAYS=ok ($own)"; fi

[ "$fail" = 0 ] && echo "$guest_pkg played a game inside the container and saved it."
exit "$fail"
