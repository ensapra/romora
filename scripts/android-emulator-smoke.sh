#!/usr/bin/env bash
# Installs Romora on a running emulator, starts it and checks it stays up without a crash or a
# missing class. Used by .github/workflows/android-emulator.yml. Usage: android-emulator-smoke.sh <apk>
set -u
apk="$1"
app=com.ensapra.romora
adb install -r "$apk" || exit 1
adb logcat -c
adb shell monkey -p "$app" -c android.intent.category.LAUNCHER 1 >/dev/null
sleep 45
adb logcat -d > logcat.txt
fail=0
if ! adb shell pidof "$app" >/dev/null; then
  echo "::error::Romora is not running 45 s after start."
  fail=1
fi
if grep -E "FATAL EXCEPTION|ClassNotFoundException: dev\.romora|NoSuchMethodError|AbstractMethodError|UnsatisfiedLinkError" logcat.txt; then
  echo "::error::Romora logged a crash or a missing class (see the logcat artifact)."
  fail=1
fi
[ "$fail" = 0 ] && echo "Romora started and kept running on the emulator."
exit "$fail"
