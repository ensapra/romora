# Releasing

Releases are batched, not one per commit. Every Monday at 06:00 UTC, if the app changed since
the last release, the Release workflow builds Windows and Linux installers, a universal macOS app (Apple silicon and Intel) and an Android APK,
and publishes them as a GitHub release whose notes list the commits since the previous one.
macOS is very experimental: if its build fails, the release goes out without macOS files.
The version is the previous release's patch number plus one. Only the newest 3 releases are
kept; older releases and their tags are deleted.

- To release right away, run the Release workflow by hand from the Actions tab (pick a minor or
  major bump there if needed).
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

Android APKs must all be signed with the same key, or Android refuses to install an update over
the app. The workflow reads it from `ANDROID_KEYSTORE_BASE64` (the keystore, base64) and
`ANDROID_KEYSTORE_PASSWORD` (key alias `romora`). Without them the APK gets a one-off debug key.
