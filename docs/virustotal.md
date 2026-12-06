# VirusTotal check

Every recomp and emulator Romora installs is checked on [VirusTotal](https://www.virustotal.com)
before a byte is downloaded, and the Store shows the result.

## How it works

- **The VirusTotal workflow** (`.github/workflows/virustotal.yml`) runs every day, and when
  the Romora profiles Addon changes on `main`. `scripts/virustotal.mjs` finds the current
  release file of each build listed in `addons/romora-profiles/entries.json` (the same way the
  app does) and looks it up on VirusTotal by its SHA-256. Entries that only come from another
  Addon (Quiver, RecompLauncher, Retro Launcher) are not looked up yet and show "not checked yet".
  Nothing is downloaded for that when GitHub publishes the file's `digest`.
- **Files without a GitHub digest** (uploaded before GitHub added them) are downloaded in the
  workflow and hashed. The hash is published too, so the app can verify those downloads.
- **Files VirusTotal has never seen** are uploaded (up to its 650 MB limit) and show as
  "scan in progress" until a later run reads the result.
- **Results are reused for 7 days**, then asked for again, since engines update. A free key
  allows 4 requests a minute and 500 a day; the script spaces its calls and stops at 400 a
  run, leaving the rest for the next day.
- **The results** go to `virustotal.json` on the `virustotal` branch. The app downloads
  `https://raw.githubusercontent.com/ensapra/romora/virustotal/virustotal.json` (no account,
  no key), keeps it for an hour, and falls back to its last copy offline.

## In the app

| Result | Store shows | Install |
| --- | --- | --- |
| No engine flags it | VirusTotal: clean (70 engines) | Yes |
| 1 or 2 engines flag it | VirusTotal: 1 of 70 engines flag it, often a false positive | Yes |
| 3 or more engines flag it | VirusTotal: 5 of 70 engines flag it as malicious | Only with Install anyway, confirmed with a second click. The download queue refuses it otherwise, and the choice covers only that exact file (by SHA-256), not later releases |
| Uploaded, waiting | VirusTotal: scan in progress | Yes |
| Not checked yet | VirusTotal: not checked yet | Yes |

The line links to the file's VirusTotal report. The threshold is `BLOCK_AT` in
`src-tauri/src/virustotal.rs`. After downloading, the file's SHA-256 must match GitHub's
digest or the workflow's hash, or it is deleted.

## Setup

Add a repository secret named `VIRUSTOTAL_API_KEY` (Settings › Secrets and variables ›
Actions) with the API key of a free VirusTotal account (profile › API key). Until it is set
the workflow does nothing and the Store shows "not checked yet". The key is never shipped
in the app.
