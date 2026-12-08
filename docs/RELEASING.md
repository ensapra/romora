# Releasing

Releases only happen by hand: run the Release workflow from the Actions tab (Actions >
Release > Run workflow, with a patch, minor or major bump). It builds Windows and Linux installers, macOS apps for Apple silicon and Intel (two .dmg files, built side by side) and an Android APK,
and publishes them as a GitHub release whose notes list the commits since the previous one.
macOS is very experimental: if a Mac build fails, the release goes out without that Mac file.
Release builds use thin LTO with parallel codegen (set in `release.yml`) to keep the run short.
The version is the previous release's number with the chosen part bumped. Only the newest 3 releases are
kept; older releases and their tags are deleted.

Tick **beta** when running the workflow for a pre-release to test: it gets the next version with a
`-beta.N` suffix (`0.1.37-beta.1`, then `-beta.2`, ...) and is published as a GitHub pre-release.
The in-app updaters only read the latest stable release, so installs on a stable version are never
offered a beta unless they turn on Settings > Downloads > Include betas (desktop and Android). A beta install is offered the next stable release. Betas
older than the newest stable release are deleted, and at most the newest 3 newer ones are kept.

- Installed copies of Romora on desktop see the new version on their next start and offer
  "Update and restart". On Android, Romora downloads the new APK itself and opens Android's
  install screen.
- macOS builds are only ad-hoc signed, not notarized by Apple, so the first start needs
  System Settings > Privacy & Security > Open Anyway. Notarizing needs
  an Apple Developer account: add its certificate and notarization secrets
  (`APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`,
  `APPLE_PASSWORD`, `APPLE_TEAM_ID`) and pass them to the macOS build in `release.yml`.

Update bundles are signed. The workflow needs two repository secrets:
`TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. The matching public
key is in `src-tauri/tauri.conf.json`.

Android's versionCode is set by `scripts/set-version.mjs` from the version (`scripts/lib/version-code.mjs`),
so every release, beta or stable, gets a higher code than the one before; Android refuses an update with a lower one.
Versions restarted at 0.1.0-beta.1 on 2026-12-08 (the old 0.1.x releases and tags were deleted); the codes start
at 10,010,001, above every code the old releases had.

Android APKs must all be signed with the same key, or Android refuses to install an update over
the app. The workflow reads it from `ANDROID_KEYSTORE_BASE64` (the keystore, base64) and
`ANDROID_KEYSTORE_PASSWORD` (key alias `romora`). Without them the APK gets a one-off debug key.
