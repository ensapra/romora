#!/usr/bin/env bash
# Disposable emulator/phone only: installs and removes every required APK. Never skip one.
set -Eeuo pipefail
trap 'echo "::error::Compatibility command failed at line $LINENO: $BASH_COMMAND" >&2' ERR
host=dev.romora.patchtest
receiver="$host/dev.romora.app.PatchTestReceiver"
files="/sdcard/Android/data/$host/files"
mkdir -p out/patching
trap 'failure_status=$?; if [ "$failure_status" -ne 0 ]; then timeout 30s adb logcat -d > out/patching/failure-logcat.txt || true; fi' EXIT
python3 tests/android-patching/save-paths.py > out/patching/required.tsv
expected=$(wc -l < out/patching/required.tsv)
completed=0
: > out/patching/results.txt
adb_transport() {
  # Buffer reads so a transport disconnect cannot publish partial evidence. Never retry
  # an app assertion (such as pidof returning 1). Call only for reads, repeatable test
  # file staging and the same APK's -r install; never repeat broadcasts or uninstall.
  local output errors status attempt
  output=$(mktemp)
  errors=$(mktemp)
  for attempt in 1 2 3; do
    if timeout 90s adb "$@" > "$output" 2> "$errors"; then
      cat "$output"
      cat "$errors" >&2
      rm -f "$output" "$errors"
      return 0
    else
      status=$?
    fi
    if ! grep -Eq 'device offline|device .* not found|no devices/emulators found|connection (reset|closed)' "$errors" \
        && { [ "$status" -ne 255 ] || [ "$1" = install ] || [[ "$*" == 'shell pm install '* ]]; }; then
      break
    fi
    echo "::warning::ADB transport disconnected (attempt $attempt of 3): $*" >&2
    timeout 30s adb wait-for-device || true
    sleep 2
  done
  cat "$output"
  cat "$errors" >&2
  rm -f "$output" "$errors"
  return "$status"
}
install_apk() {
  # Stage first rather than holding a streamed package-install session open. Retrying
  # this exact -r update after a lost response preserves the app's existing data.
  adb_transport install --no-streaming -r "$@"
}
install_apk tests/android-patching/app/build/outputs/apk/debug/app-debug.apk
adb shell mkdir -p "$files"
device_abis=$(adb_transport shell getprop ro.product.cpu.abilist)
invoke() {
  adb logcat -c
  # adb shell joins its arguments into a remote shell command. Quote there as well,
  # preserving empty patch arguments and save paths such as Dusklight's "Card A".
  # Return once Android accepts the request; completion is checked below. Large APK
  # patches must not keep an idle ADB shell open for the entire signing operation.
  command=$(python3 - "$receiver" "$1" "${2:-}" "${3:-}" <<'PY'
import shlex, sys
print(shlex.join(["am", "broadcast", "--async", "-n", sys.argv[1], "--es", "operation", sys.argv[2],
                  "--es", "package", sys.argv[3], "--es", "subpath", sys.argv[4]]))
PY
)
  adb shell "$command" >/dev/null
  for _ in $(seq 1 180); do
    result=$(adb_transport logcat -d -s RomoraPatchTest:I '*:S')
    if [[ "$result" == *"FAIL "* ]]; then echo "$result"; return 1; fi
    if [[ "$result" == *"PASS $1"* ]]; then return 0; fi
    sleep 1
  done
  echo "::error::No patch-test response: $*"; return 1
}
install_patched() {
  local expected_hash actual_hash result
  expected_hash=$(adb_transport exec-out run-as "$host" sha256sum files/patched.apk)
  expected_hash=${expected_hash%% *}
  [[ "$expected_hash" =~ ^[0-9a-f]{64}$ ]] || { echo "::error::Invalid device APK checksum"; return 1; }
  # The shell opens the staging file as the shell UID; run-as only reads the debug
  # host's private output. Keep the patched APK on-device for installation, avoiding
  # a large pull/re-upload that is unnecessary for the compatibility assertions.
  adb_transport shell "run-as $host cat files/patched.apk > /data/local/tmp/romora-patch-test.apk"
  actual_hash=$(adb_transport shell sha256sum /data/local/tmp/romora-patch-test.apk)
  [ "${actual_hash%% *}" = "$expected_hash" ] || { echo "::error::Staged APK checksum differs"; return 1; }
  result=$(adb_transport shell pm install -r "$@" /data/local/tmp/romora-patch-test.apk)
  echo "$result"
  [[ "$result" == *Success* && "$result" != *Failure* ]] || { echo "::error::Patched APK install did not succeed"; return 1; }
}
# Keep the app list off stdin: adb shell can consume stdin even without input data.
while IFS=$'\t' read -r name apk package subpath <&3; do
  echo "::group::$name ($package)"
  # Prefer a complete native-library ABI supported by this device. Some APKs include
  # only helper libraries for x86_64, causing Android's automatic selection to crash.
  app_abi=$(python3 - "$name" "$device_abis" <<'PY'
import sys
with open("apps/list.txt") as source:
    available = next(line.split()[3] for line in source if line.split()[0] == sys.argv[1])
if available != "none":
    matching = [abi for abi in sys.argv[2].strip().split(",") if abi in available.split(",")]
    if not matching:
        raise SystemExit("No complete APK ABI is supported by this device: " + sys.argv[1])
    print(matching[0])
PY
)
  abi_args=()
  if [ -n "$app_abi" ]; then abi_args=(--abi "$app_abi"); echo "Installing complete ABI: $app_abi"; fi
  adb uninstall "$package" >/dev/null 2>&1 || true
  adb push "$apk" "$files/input.apk" >/dev/null
  invoke patch
  install_patched "${abi_args[@]}" -g
  invoke roundtrip "$package" "$subpath"
  invoke roundtrip "$package" "data/romora-provider-test.bin"
  # Shell is a different UID and must not be able to read a save through the provider.
  denied=$(adb_transport shell content query --uri "content://$package.romora.saves/tree/root/document/data" 2>&1 || true)
  [[ "$denied" == *SecurityException* ]] || { echo "::error::Unauthorized save access was not rejected"; exit 1; }
  # Patching the original again uses the same Android Keystore key; Android's update must
  # preserve both private and app-specific external saves.
  invoke patch
  install_patched "${abi_args[@]}"
  invoke check "$package" "$subpath"
  invoke check "$package" "data/romora-provider-test.bin"
  adb logcat -c
  adb shell monkey -p "$package" -c android.intent.category.LAUNCHER 1 >/dev/null
  sleep 10
  adb_transport shell pidof "$package" >/dev/null || { adb_transport logcat -d > "out/patching/$name-logcat.txt"; echo "::error::$name exited after launch"; exit 1; }
  adb_transport exec-out screencap -p > "out/patching/$name.png"
  adb_transport logcat -d > "out/patching/$name-logcat.txt"
  echo "$name: install, authenticated save roundtrip, caller rejection, update preservation, launch PASS" | tee -a out/patching/results.txt
  adb uninstall "$package" >/dev/null
  completed=$((completed + 1))
  echo "::endgroup::"
done 3< out/patching/required.tsv
[ "$expected" -gt 0 ] && [ "$completed" -eq "$expected" ] || {
  echo "::error::Only $completed of $expected required apps completed"; exit 1;
}
echo "PASS: all $completed required apps completed"
