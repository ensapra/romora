#!/usr/bin/env bash
# Disposable emulator/phone only: installs and removes every required APK. Never skip one.
set -euo pipefail
host=dev.romora.patchtest
receiver="$host/dev.romora.app.PatchTestReceiver"
files="/sdcard/Android/data/$host/files"
mkdir -p out/patching
trap 'failure_status=$?; if [ "$failure_status" -ne 0 ]; then timeout 30s adb logcat -d > out/patching/failure-logcat.txt || true; fi' EXIT
python3 tests/android-patching/save-paths.py > out/patching/required.tsv
adb install -r tests/android-patching/app/build/outputs/apk/debug/app-debug.apk
adb shell mkdir -p "$files"
invoke() {
  adb logcat -c
  # adb shell joins its arguments into a remote shell command. Quote there as well,
  # preserving empty patch arguments and save paths such as Dusklight's "Card A".
  command=$(python3 - "$receiver" "$1" "${2:-}" "${3:-}" <<'PY'
import shlex, sys
print(shlex.join(["am", "broadcast", "-n", sys.argv[1], "--es", "operation", sys.argv[2],
                  "--es", "package", sys.argv[3], "--es", "subpath", sys.argv[4]]))
PY
)
  adb shell "$command" >/dev/null
  for _ in $(seq 1 180); do
    result=$(adb logcat -d -s RomoraPatchTest:I '*:S')
    if [[ "$result" == *"FAIL "* ]]; then echo "$result"; return 1; fi
    if [[ "$result" == *"PASS $1"* ]]; then return 0; fi
    sleep 1
  done
  echo "::error::No patch-test response: $*"; return 1
}
pull_patched() {
  # Retry only this read-only transfer; an interrupted stream must never reach install.
  for attempt in 1 2 3; do
    if timeout 90s adb exec-out run-as "$host" cat files/patched.apk > "$1.part"; then
      mv "$1.part" "$1"
      return 0
    fi
    echo "::warning::Patched APK transfer failed (attempt $attempt of 3)"
    timeout 30s adb wait-for-device || true
    sleep 2
  done
  echo "::error::Could not retrieve the patched APK from the debug host"
  return 1
}
while IFS=$'\t' read -r name apk package subpath; do
  echo "::group::$name ($package)"
  adb uninstall "$package" >/dev/null 2>&1 || true
  adb push "$apk" "$files/input.apk" >/dev/null
  invoke patch
  pull_patched "out/patching/$name.apk"
  adb install -r -g "out/patching/$name.apk"
  invoke roundtrip "$package" "$subpath"
  invoke roundtrip "$package" "data/romora-provider-test.bin"
  # Shell is a different UID and must not be able to read a save through the provider.
  denied=$(adb shell content query --uri "content://$package.romora.saves/tree/root/document/data" 2>&1 || true)
  [[ "$denied" == *SecurityException* ]] || { echo "::error::Unauthorized save access was not rejected"; exit 1; }
  # Patching the original again uses the same Android Keystore key; Android's update must
  # preserve both private and app-specific external saves.
  invoke patch
  pull_patched "out/patching/$name-update.apk"
  adb install -r "out/patching/$name-update.apk"
  invoke check "$package" "$subpath"
  invoke check "$package" "data/romora-provider-test.bin"
  adb logcat -c
  adb shell monkey -p "$package" -c android.intent.category.LAUNCHER 1 >/dev/null
  sleep 10
  adb shell pidof "$package" >/dev/null || { adb logcat -d > "out/patching/$name-logcat.txt"; echo "::error::$name exited after launch"; exit 1; }
  adb exec-out screencap -p > "out/patching/$name.png"
  adb logcat -d > "out/patching/$name-logcat.txt"
  echo "$name: install, authenticated save roundtrip, caller rejection, update preservation, launch PASS" | tee -a out/patching/results.txt
  adb uninstall "$package" >/dev/null
  echo "::endgroup::"
done < out/patching/required.tsv
