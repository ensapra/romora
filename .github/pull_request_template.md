## What this changes

<!-- One or two sentences. Link the issue if there is one. -->

## Adding or changing a port or emulator

Skip this part if your pull request doesn't touch `catalog/`. See [CONTRIBUTING.md](https://github.com/ensapra/romora/blob/main/CONTRIBUTING.md).

- [ ] Links only to the project's own official releases, which contain no game data, BIOS or keys
- [ ] `node scripts/check-catalog.mjs` passes on my machine
- [ ] Launch arguments, `[setup]` keys and save folders come from the emulator's own source or a config file it wrote, not guesses (link: )
- [ ] Every build's saves are covered: `{saves}` in `[setup]` or `args`, `[[saves]]`, or `saves_note` / `no_saves`
- [ ] Android builds: `[builds.android]` sits right below the android build, `package` is the app id inside the APK
- [ ] I tried it in Romora on: <!-- Windows / Linux / macOS / Android, or "not tried" -->

CI installs each entry you change on Linux, Windows and macOS and starts it; the Test jobs' summary shows the results.
