# The showcase film and the README screenshots

Both are made from the real interface in the web preview, with the sample library in
`src/lib/api/mock/showcase.ts` (`?showcase`; `?demo` keeps the 12 games the UI tests use). It is
sample data: the pictures show the interface, not proof that a feature works.

**Publish neither before a release people can download has everything they show.**

## Screenshots

`npm run screenshots` takes all of them into `docs/screenshots/` (`SHOTS=port,store node
scripts/screenshots.mjs` for some). It needs the network, Playwright's Chromium and the Inter font,
and fails when a picture in view did not load.

## Film

```sh
npm run build:preview
node scripts/showcase/record.mjs          # films the interface: journey browse hand dual phone
node scripts/showcase/render.mjs stills   # a review still of every scene
node scripts/showcase/render.mjs draft    # the whole film, small and rough
node scripts/showcase/render.mjs film     # master, README version, poster and sound
```

Everything lands in `build-showcase/` (not in git; `ROMORA_SHOWCASE_DIR` moves it): `takes/`,
`stills/`, and `out/` with `romora-showcase.mp4` (1920x1080, 60 fps, H.264),
`romora-showcase-readme.mp4` and `romora-showcase-readme.webp` (each under 10 MB; `romora.mp4` and
`romora.webp` in `docs/showcase/`) and `poster.png`. ffmpeg with libx264 is needed (`FFMPEG`
points to one), and a Chromium (`ROMORA_TEST_CHROMIUM`). `PARTS` sets how many pages draw at once,
`POSTER` the poster's second, `QUALITY` the samples a frame (4 for the master). The film
is 33 seconds, drawn one second at a time; a render that stops goes on from the last finished second.

The logo, wordmark, colours and fonts are in `docs/brand/` (`STYLE.md`), for this film and later ones.

| File | What it does |
|---|---|
| `record.mjs` | The takes: which device, which buttons, how long. Change one, then record it by name. |
| `recorder.mjs` | Steps the page's clock 1/60 s at a time and saves each frame at 2x, so nothing stutters. |
| `film/score.js` | The clock of picture and music: 120 beats a minute, swung, and the moment of everything that happens. Move a moment here and both follow. |
| `film/film.js` | The film as a function of time: scenes, camera, captions, and what flies between them. |
| `film/devices.js` | The devices, modelled in three.js. Buttons light up from the presses in the take. |
| `film/stage.js` | The room: lights, reflections, glow and motion blur. |
| `sound.mjs` | The music: one shuffled electronic piece on the film's beats, with a pulsing sequence, a warm bass and a steady kick. The only effect is one soft swish, always the same, where the camera sweeps to a new scene and where the green dot reaches the r. |
| `synth.mjs` | The synthesiser that plays it, and the mix. There are no recordings, so nothing to fetch or license. |

The running game is real footage, kept out of git: `takes/play-monitor/` and `takes/play-handheld/`,
1600x900 at 60 frames a second, with a `take.json` like the other takes (`{ "frames": […], "events":
[], "marks": {} }`). Without them the game's artwork shows.

Three things aren't a straight recording: setting up The Wind Waker HD is sped up to four seconds;
the game on the handheld was recorded on a PC, like the one on the monitor; and the upper screen of
the two-screen handheld is Android's own (`src-tauri/android/SecondScreen.kt`), so it is laid out
from what Romora sends it.

| Seconds | What is seen | Words |
|---|---|---|
| 0–4 | A wall of covers drops into Romora's library, three to a beat | Your games, on RomM or local. Romora brings them to you. |
| 4–8 | A game, and the ways to play it | Pick a game. Port or emulator? Your choice. |
| 8–12 | Its three steps, side by side with Romora's own | Your game, your port, your save |
| 12–14 | The game, running | Press Play. |
| 14–19 | The save goes over to a handheld, and the game goes on there | Your save syncs through RomM. Carry on where you left off. |
| 19–24 | The Store: ports, then emulators | Browse ports and emulators. Small: Sources are Addons. You can build your own. |
| 24–27 | Every device, one after the other | Windows. macOS. Linux. Android. |
| 27–33 | The r, its green dot sticking to it from the right, then the other letters | Free and open source |
