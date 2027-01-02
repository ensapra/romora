#!/usr/bin/env bash
# Checks the background save check (src-tauri/src/background.rs) on a running emulator that has
# Romora installed: a save made while Romora is closed reaches RomM without its window, and the
# window can then open in the same process. Then, as soon as a game closes: closing the
# app a game is played in, and locking the device in it, each send the save. RomM is android-save-check.py on this computer.
# Used by .github/workflows/android-emulator.yml. Needs an emulator image that allows `adb root`.
set -u
app=com.ensapra.romora
port=8765
data="/data/data/$app"
work=$(mktemp -d)
python3 "$(dirname "$0")/android-save-check.py" "$port" "$work" 2> romm-requests.txt &
romm=$!
trap 'kill "$romm" 2>/dev/null' EXIT

fail() {
  echo "::error::$1"
  if [ "$(timeout 10 adb get-state 2>/dev/null)" != device ]; then
    echo "::error::The emulator itself stopped, so this says nothing about Romora. Run the job again."
    exit 1
  fi
  adb shell "cat $data/logs/romora.log" | tail -60
  adb logcat -d > logcat-save-check.txt
  exit 1
}
# Tries a command every second, up to $1 times.
until_ok() {
  local tries=$1
  shift
  for _ in $(seq "$tries"); do "$@" && return 0; sleep 1; done
  return 1
}
log_has() { adb shell "cat $data/logs/romora.log 2>/dev/null" | grep -q "$1"; }
start() { adb shell monkey -p "$app" -c android.intent.category.LAUNCHER 1 >/dev/null; }

timeout 60 adb root >/dev/null
timeout 60 adb wait-for-device || fail "The emulator is not there."
adb shell pm clear "$app" >/dev/null
adb shell appops set --uid "$app" MANAGE_EXTERNAL_STORAGE allow
adb shell svc wifi enable
adb shell svc data enable
until_ok 60 adb shell "ping -c 1 -W 1 10.0.2.2 >/dev/null 2>&1" || fail "The emulator has no connection."

# Signed in, and one game played through Romora before with RetroArch.
cat > "$work/config.json" <<JSON
{"source": {"kind": "romm", "url": "http://10.0.2.2:$port", "username": "test", "access_expires_at": 0}}
JSON
# The sign-in, where Romora keeps it on Android (src-tauri/src/secrets.rs).
cat > "$work/secrets.json" <<'JSON'
{"romm": "{\"access_token\": \"rmm_test\", \"refresh_token\": \"\"}"}
JSON
echo '{"romm:1": {"choice": "libretro--retroarch"}}' > "$work/play.json"
echo '{}' > "$work/placed.json"
game="$data/saves/gba/Test Game"
owner=$(adb shell stat -c %u "$data" | tr -d '\r')
adb shell "mkdir -p '$game'"
adb push "$work/config.json" "$data/config.json" >/dev/null
adb push "$work/play.json" "$data/play.json" >/dev/null
adb push "$work/secrets.json" "$data/secrets.json" >/dev/null
adb push "$work/placed.json" "$data/placed.json" >/dev/null
adb shell "mv '$data/placed.json' '$game/.romora-placed.json' && touch -d @\$((\$(date +%s) - 600)) '$game/.romora-placed.json'"
adb shell "chown -R $owner:$owner $data/config.json $data/secrets.json $data/play.json $data/saves && restorecon -R $data"

# Opened once, so Android knows the check. Then Android closes Romora.
adb logcat -c
start
until_ok 60 log_has "started on" || fail "Romora did not start."
scheduled() { adb shell dumpsys jobscheduler "$app" | grep -q "dev.romora.app.SaveCheckJob"; }
until_ok 30 scheduled || fail "Opening Romora did not set up the background check."
# Android hides notifications until they are allowed: Romora asks, and then the one that stays shows.
asks() { adb shell dumpsys activity activities | grep -q "GrantPermissionsActivity"; }
until_ok 30 asks || fail "Romora did not ask to show notifications."
adb shell pm grant "$app" android.permission.POST_NOTIFICATIONS
adb shell input keyevent KEYCODE_BACK
start
shown() { adb shell dumpsys notification --noredact | grep "NotificationRecord" | grep "pkg=$app" | grep -q "save_sync"; }
until_ok 30 shown || fail "The notification of the background save sync does not show."
echo "The notification shows."
sleep 5
adb shell input keyevent KEYCODE_HOME
sleep 3
adb shell "kill -9 \$(pidof $app)"
sleep 3
# Android may clear the cache at any time: the check has to do without it.
adb shell "rm -rf $data/logs/* $data/cache/addons"

# RetroArch, opened on its own, saves two minutes ago.
folder=/storage/emulated/0/Romora/retroarch/saves
adb shell "mkdir -p $folder"
saves() { adb shell "printf '$1' > '$folder/Test Game.srm'"; }
saves "level 2"
adb shell "touch -d @\$((\$(date +%s) - 120)) '$folder/Test Game.srm'"

adb shell cmd jobscheduler run -f "$app" 4201 || fail "Android has no background check to run."
uploaded() { [ "$(cat "$work/Test Game.srm" 2>/dev/null)" = "$1" ]; }
until_ok 90 uploaded "level 2" || fail "The save did not reach RomM."
# Last played is when that save was made, two minutes ago.
played=$(adb shell "cat $data/play.json" | tr -dc '0-9a-z_:,' | sed -n 's/.*last_played:\([0-9]*\).*/\1/p')
made=$(adb shell "stat -c %Y '$folder/Test Game.srm'" | tr -d '\r')
[ -n "$played" ] && [ "$played" = "$made" ] || fail "Last played is '$played', but the save was made at $made."
until_ok 60 log_has "Background save check done" || fail "The background check did not finish."
log_has "started on" && fail "Romora's window opened during the background check."
pid=$(adb shell pidof "$app")
[ -n "$pid" ] || fail "Romora's process ended during the background check."
echo "The save reached RomM without Romora's window."

start
until_ok 60 log_has "started on" || fail "Romora did not open after a background check."
sleep 15
[ "$(adb shell pidof "$app")" = "$pid" ] || fail "Romora crashed or restarted when it opened after a background check."
adb exec-out screencap -p > save-check-opened.png || true
adb logcat -d > logcat-save-check.txt
grep -E "FATAL EXCEPTION|ClassNotFoundException: dev\.romora|NoSuchMethodError|UnsatisfiedLinkError|The background save check failed" logcat-save-check.txt && fail "Romora logged a crash."
echo "Romora then opened in the same process."

# As soon as a game closes. Android's Settings app stands in for RetroArch.
player=com.android.settings
adb shell appops set "$app" android:get_usage_stats allow
echo '{"id": "libretro--retroarch", "version": "1", "file": "retroarch.apk", "path": "", "package": "'"$player"'"}' > "$work/romora.json"
adb push "$work/romora.json" "$data/romora.json" >/dev/null
adb shell "mkdir -p $data/emulators/retroarch && mv $data/romora.json $data/emulators/retroarch/ && chown -R $owner:$owner $data/emulators && restorecon -R $data"
watching() { adb shell pidof "$app" >/dev/null && adb shell dumpsys activity services "$app" | grep -q "SaveWatchService.*}" && adb shell dumpsys activity services "$app" | grep -q "isForeground=true"; }
until_ok 60 watching || fail "Romora did not start waiting for games to close."
sleep 5
adb shell input keyevent KEYCODE_HOME
sleep 3
adb shell "kill -9 \$(pidof $app)"
adb shell "rm -f $data/logs/*"
until_ok 90 watching || fail "Android did not start the wait for games again after ending Romora."

adb shell am start -a android.settings.SETTINGS >/dev/null
sleep 8
saves "level 3"
adb shell input keyevent KEYCODE_HOME
until_ok 60 uploaded "level 3" || fail "Closing the game did not send its save."
echo "Closing the game sent its save."
sleep 5
adb shell am start -a android.settings.SETTINGS >/dev/null
sleep 8
saves "level 4"
adb shell input keyevent KEYCODE_SLEEP
until_ok 60 uploaded "level 4" || fail "Locking the device did not send the save."
adb shell input keyevent KEYCODE_WAKEUP
log_has "started on" && fail "Romora's window opened by itself."
echo "Locking the device sent the save. Neither opened Romora's window."
adb logcat -d > logcat-save-check.txt
grep -E "FATAL EXCEPTION.*romora|UnsatisfiedLinkError|The background save check failed" logcat-save-check.txt && fail "Romora logged a crash."
exit 0
