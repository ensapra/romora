# The save bridge for Android apps

Android keeps each app's own folders to itself. So that Romora can sync the saves in them, it adds
a small save provider to every port and emulator it installs. Settings > Store > **Sync saves of
Android apps** switches this off; then new installs come as they are, and official copies update
normally. An official copy signed with another key than the download (another store's build, say)
can't be replaced either: Romora compares the signatures once the APK is here, asks whether to
uninstall that copy, and then installs the APK it already has. An app that already has the bridge keeps getting updates with it, whatever the switch
says. It needs Android 8: older devices install apps as they come.

There is one rule for every app, also those that keep saves in shared storage (RetroArch): fewer
cases to get wrong, and an app whose Addon later names a folder of its own needs no reinstall.

The patch is generic. It changes the binary manifest, adds one dependency-free dex and a caller
certificate pin, and signs the result using Android's APK signer. Original dex, resources, native
libraries, package identity and launch intents are preserved. Stored native libraries retain
16 KB ZIP alignment. APKs are streamed through temporary files rather than unpacked into memory.
There are no storage hooks, native shims, polling services, runtime compilers or per-app patches.
ARSCLib 1.3.8 (Apache-2.0) edits the manifest; apksig 8.6.1 (Apache-2.0) signs and verifies APKs.
Their dependencies stay in Romora; only the provider dex goes into installed apps.

The provider exposes two document roots: `data` (the app's private data directory) and `files`
(its app-specific external files directory). Each request checks the calling UID and Romora's
pinned signing certificate. URI grants cannot bypass these checks. Canonical path checks reject
traversal and symlinks. The provider has no Files-picker integration or background component.

Existing Addon save rules translate `{app_data}` and `{app_files}` into those roots. Save layouts,
console overrides, wildcard matching and archive names retain their existing behavior. Only the
configured save subtree is copied into a per-game snapshot. Romora pulls before restore and on
return, pushes restored saves before launch, and refreshes the snapshot while checking for stable
files. Pulls prune removed files and copy changed sizes or timestamps (including older ones),
so stability checks avoid recopying an unchanged save tree. Restores write even if their timestamps are older.
After a change of playthrough, a push also names the files that belong to the one left: Romora has
backed them up, and the provider deletes exactly those (a file, or a folder once empty; never a
root). Apps patched by a Romora before 0.1.2 can't delete: Romora stops the launch and asks to
update or reinstall the app instead of starting it with the wrong save.
Each file is written under a temporary name, checked, then renamed over the old one, so a push
that is cut short never leaves half a save. Apps patched before that existed can't rename: there
the file is written in place, after what it held was backed up.
Provider failures leave the game's sync pending. RetroArch retains its configured shared save
folder and the existing shared-storage permission flow.

## Installation and updates

Romora verifies the source APK signature before patching and verifies the patched APK before
opening Android's normal install prompt. Invalid signatures, split APKs and shared-user apps are
rejected. There is no silent fallback to an unpatched install. Romora never changes signature
checks inside an app; apps that require their original signing identity may refuse to work.

Android only updates an app with one signed by the same key, so a copy from anywhere else (a
store, the project's own page, another Romora) has to go first. Romora checks before it downloads
anything (`platform/patched.rs`) and asks: uninstalling deletes that app's data, so its saves have
to be backed up first. Yes opens Android's own uninstall screen, and once the app is gone the
install carries on. Nothing is ever uninstalled without that. Saves still waiting in an app Romora
can reach are collected before it is uninstalled; if that fails, Romora says
which saves would be lost and only goes on when the player picks "Uninstall anyway". What Romora remembers
having put in an app counts only for that install of it (Android's first install time), so an app
uninstalled anywhere gets its saves again. Until then the copy stays as it is
and Play works with it, but its own folders are out of reach, so saves in them don't sync.

A non-exportable RSA signing key is generated in Android Keystore for each app on this Romora
installation. Separate keys preserve signature-based isolation between apps. Each key is reused
for that app's patched updates. Updating Romora preserves it; uninstalling Romora or
clearing its data loses it. Another phone gets a different key. Keep Romora installed and export
saves before resetting it. Key loss means patched apps need a save backup and a fresh install.

## Coming from the 0.1.2 betas

Those betas ran apps in a container inside Romora instead. It is gone, and its apps with it:
install them again from the Store. On the first start Romora copies the save of every game played
there to that game's backups (`launcher/container_rescue.rs`), using the same Addon save rules;
restore it from the game's info. The save the game has now is not replaced. The old folders stay
until **Old app container** is cleared in Settings > Library.

## Required apps and evidence

`tests/android-patching/required-apps.json` names Dusklight, Wind Waker HD, Eden, Peanuts Native,
Banana Native, ARMSX2, ARMSX3, Cemu, PPSSPP, Dolphin (Wii), Vita3K, melonDS, RetroArch and SkyEmu.
The Rust route test checks their production Addon save rules. No special patch configuration is
needed for any of them.

The **Android APK patching** PR workflow builds a small test host using production
patch wiring, then runs host tests for real APK signatures, binary manifests, unchanged original
content, multidex, ZIP alignment, double-patch rejection and shared-user rejection. Its device
test requires every APK download and checks patch/install, authenticated save read/write at the
Addon path, traversal rejection, unauthorized shell rejection, repeat patch/update preserving
saves, and a launch smoke test. Missing downloads or unsupported ABIs fail; they never count as
support. Screenshots, logs and results are uploaded as `apk-patching-evidence`.

Eden and Banana test downloads use versioned official URLs and SHA-256 checksums in
`tests/android-patching/pinned-apks.json`, because their release-list API rejects CI requests.
When updating these fixtures, download the new official release and update its URL, version
and checksum together. Download or checksum failures still fail the compatibility gate.
CI caches these two fixtures after successful download and validation, before device tests.
The cache key includes the pin file, and cached APKs must pass the same checksum validation.

These are synthetic save round trips and launch checks, not proof of game-specific save behavior.
Actual gameplay, RomM upload/restore and rendering still require the appropriate game assets and
an arm64 phone, especially for arm64-only ports. Do not label an app verified solely because its save rule exists or an APK signs.

The test script installs and uninstalls apps: use only a disposable emulator or phone.

## Local checks

With Java 21, Android SDK 35 and Gradle 9.9.2 available (matching Tauri's generated project):

```sh
node tests/android-patching/setup.mjs
gradle -p tests/android-patching :app:assembleDebug
```

Run `:app:testPatchHost` with `-PpatchTestKeystore=/path/to/disposable-test.jks` for the host tests;
the workflow shows how to generate that test-only key. Gradle resolves the test dependencies.
For the device test, run `scripts/android-patching-download.sh`, then
`scripts/android-patching-test.sh` against a disposable device. It derives the save paths from the production Addon entries.
