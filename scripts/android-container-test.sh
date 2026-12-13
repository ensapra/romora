#!/usr/bin/env bash
# EXPERIMENTAL: on a running emulator, installs the container build of Romora, installs an
# emulator APK into its app container, starts it there and checks that it shows on screen.
# Used by .github/workflows/android-container-test.yml.
# Usage: android-container-test.sh <romora-container.apk> <guest.apk> <guest package>
set -u
apk="$1"; guest="$2"; guest_pkg="$3"
app=com.ensapra.romora.container
receiver="$app/dev.romora.app.ContainerTestReceiver"
mkdir -p out

# -g grants runtime permissions up front, so no permission dialog covers the screen.
adb install -r -g "$apk" || exit 1
adb logcat -c
# Start Romora once so the engine sets itself up, as on a phone.
adb shell monkey -p "$app" -c android.intent.category.LAUNCHER 1 >/dev/null
sleep 20

# The APK goes where Romora's own downloads go (its external files folder).
dir="/sdcard/Android/data/$app/files"
adb shell mkdir -p "$dir"
adb push "$guest" "$dir/guest.apk" >/dev/null || exit 1

wait_for() { # <pattern> <seconds>
  for _ in $(seq 1 "$2"); do
    adb logcat -d -s RomoraContainerTest:* | grep -q "$1" && return 0
    sleep 1
  done
  return 1
}

adb shell am broadcast -n "$receiver" -a dev.romora.container.INSTALL --es path "$dir/guest.apk"
wait_for "INSTALL\|FAILED" 180 || echo "::warning::No install result after 3 minutes."
adb logcat -d -s RomoraContainerTest:*

# Romora stays in front, as when a player presses Play.
adb shell monkey -p "$app" -c android.intent.category.LAUNCHER 1 >/dev/null
sleep 5
adb logcat -c
adb shell am broadcast -n "$receiver" -a dev.romora.container.START --es package "$guest_pkg"
sleep 30

adb logcat -d > out/logcat.txt
adb exec-out screencap -p > out/screen.png
# How much of the screen is drawn (not black), and a small copy of it for the job log, so the
# result can be read without downloading artifacts.
python3 - out/screen.png > out/screen.txt <<'PY'
import sys, base64, io
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
w, h = im.size
px = list(im.resize((w // 4, h // 4)).getdata())
lit = sum(1 for r, g, b in px if r + g + b > 60) / len(px)
print(f"LIT={lit:.3f}")
small = im.resize((w // 6, h // 6))
buf = io.BytesIO(); small.save(buf, "PNG", optimize=True)
print("SCREEN_PNG_B64=" + base64.b64encode(buf.getvalue()).decode())
PY
adb shell dumpsys window > out/window.txt
adb shell dumpsys activity activities > out/activities.txt
adb shell ps -A -o PID,NAME > out/ps.txt

echo "::group::What is on screen"
grep -E "mCurrentFocus|mFocusedApp" out/window.txt
grep -E "topResumedActivity|ResumedActivity" out/activities.txt | head -5
echo "::endgroup::"
grep LIT out/screen.txt
echo "::group::Screenshot (base64 PNG)"
grep SCREEN_PNG_B64 out/screen.txt
echo "::endgroup::"
echo "::group::Container processes"
grep -E "$app|$guest_pkg" out/ps.txt
echo "::endgroup::"
pids=$(awk -v a="$app" -v g="$guest_pkg" 'index($2, a) == 1 || index($2, g) == 1 { print $1 }' out/ps.txt | paste -sd'|')
echo "::group::Log of the container's processes ($pids) and the activity manager"
grep -E "^[0-9-]+ [0-9:.]+ +($pids) |ActivityTaskManager|ActivityManager|Background activity|FATAL|Fatal signal|DEBUG   :" out/logcat.txt | grep -vE "CorpusConfigHelper|Conscrypt" | head -300
echo "::endgroup::"

fail=0
# Android shows the app's own name on the container's window.
if ! grep -qE "mCurrentFocus=.*$guest_pkg/" out/window.txt; then
  echo "::error::$guest_pkg is not in focus after start."
  fail=1
fi
# The container renames its app process after the app inside.
if ! grep -E " ($guest_pkg|$app:p[0-9]+)$" out/ps.txt >/dev/null; then
  echo "::error::No process of $guest_pkg is running."
  fail=1
fi
if grep -qE "FATAL EXCEPTION|Fatal signal" out/logcat.txt; then
  echo "::error::A crash was logged."
  fail=1
fi
lit=$(sed -n 's/^LIT=//p' out/screen.txt)
if python3 -c "import sys; sys.exit(0 if float('${lit:-0}') < 0.02 else 1)"; then
  echo "::error::The screen is black (${lit:-?} of it drawn)."
  fail=1
fi
[ "$fail" = 0 ] && echo "$guest_pkg started inside the container and is on screen."
exit "$fail"
