#!/usr/bin/env bash
# Installs Romora on a running emulator, starts it and checks it stays up without a crash or a
# missing class. Then adds a second screen, as on the AYN Thor, and checks the game art takes the
# main screen and Romora moves to the other without restarting, where the keyboard still opens.
# Used by .github/workflows/android-emulator.yml. Usage: android-emulator-smoke.sh <apk>
set -u
apk="$1"
app=com.ensapra.romora
adb install -r "$apk" || exit 1
# Offline, so this older build doesn't download its own update and put that over the page.
adb shell svc wifi disable
adb shell svc data disable
adb logcat -c
start() { adb shell monkey -p "$app" -c android.intent.category.LAUNCHER 1 >/dev/null; }
start
sleep 15
# A just booted emulator can fail to make any process ("fork() failed"), before Romora's code runs.
# Only that is tried again: a crash of Romora's own still fails below.
if adb logcat -d | grep -q "ActivityManager: Failure starting process $app"; then
  echo "::warning::The emulator could not start a process for Romora; trying once more."
  start
fi
sleep 45
adb logcat -d > logcat.txt
fail=0
if ! adb shell pidof "$app" >/dev/null; then
  echo "::error::Romora is not running 45 s or more after start."
  fail=1
fi
if grep -E "FATAL EXCEPTION|ClassNotFoundException: dev\.romora|NoSuchMethodError|AbstractMethodError|UnsatisfiedLinkError" logcat.txt; then
  echo "::error::Romora logged a crash or a missing class (see the logcat artifact)."
  fail=1
fi
[ "$fail" = 0 ] && echo "Romora started and kept running on the emulator."
[ "$fail" = 0 ] || exit 1

# The display each activity is on: "<display> <activity>" lines.
placed() {
  adb shell dumpsys activity activities | tr -d '\r' | awk '
    /^ *Display #[0-9]+/ { match($0, /#[0-9]+/); d = substr($0, RSTART + 1, RLENGTH - 1) }
    /Hist +#[0-9]+: ActivityRecord/ && /GameArtActivity/ { print d, "art" }
    /Hist +#[0-9]+: ActivityRecord/ && /MainActivity/ { print d, "ui" }' | sort -u
}
pid=$(adb shell pidof "$app")
# The emulator itself can crash; without this every step below would wait for it.
alive() {
  [ "$(timeout 10 adb get-state 2>/dev/null)" = device ] && return
  echo "::error::The emulator itself stopped, so this says nothing about Romora. Run the job again."
  exit 1
}
adb logcat -c
adb shell settings put global overlay_display_devices 1240x1080/420
sleep 15
alive
two=$(placed)
echo "Two screens: $two"
adb exec-out screencap -p > two-screens-main.png || true
second=$(adb shell dumpsys SurfaceFlinger --display-id 2>/dev/null | tr -d '\r' | awk '/Overlay|Virtual/ { print $2; exit }')
[ -n "$second" ] && adb exec-out screencap -p -d "$second" > two-screens-second.png
if ! grep -q "^0 art$" <<<"$two" || ! grep -qE "^[1-9][0-9]* ui$" <<<"$two"; then
  echo "::error::With two screens, the art should be on the main one and Romora on the other."
  fail=1
fi
# Typing on the second screen: tap the welcome's first answer, then past the second one to Continue,
# then tap down the page until one lands on the server address and the keyboard opens.
ui=$(awk '$2 == "ui" { print $1 }' <<<"$two" | tail -1)
adb shell settings put secure show_ime_with_hard_keyboard 1
adb shell input -d "$ui" tap 266 800
sleep 1
for key in TAB TAB ENTER; do adb shell input -d "$ui" keyevent "KEYCODE_$key"; sleep 1; done
sleep 2
adb exec-out screencap -p > two-screens-address.png || true
alive
keyboard=no
for y in $(seq 300 45 840); do
  adb shell input -d "$ui" tap 450 "$y"
  sleep 2
  if adb shell dumpsys input_method | grep -q "mInputShown=true"; then keyboard=yes; break; fi
done
echo "Keyboard on the second screen: $keyboard"
adb exec-out screencap -p > two-screens-keyboard.png || true
if [ "$keyboard" = no ]; then
  echo "::error::The keyboard didn't open for Romora on the second screen."
  fail=1
fi
adb shell settings delete global overlay_display_devices >/dev/null
sleep 8
one=$(placed)
echo "One screen again: $one"
if [ "$one" != "0 ui" ]; then
  echo "::error::Romora should be back alone on the main screen."
  fail=1
fi
if [ "$(adb shell pidof "$app")" != "$pid" ]; then
  echo "::error::Romora restarted while its screens changed."
  fail=1
fi
adb logcat -d > logcat-two-screens.txt
if grep -E "FATAL EXCEPTION|ClassNotFoundException: dev\.romora|RomoraSecondScreen" logcat-two-screens.txt; then
  echo "::error::Romora logged a problem while its screens changed."
  fail=1
fi
exit "$fail"
