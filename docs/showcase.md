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
node scripts/showcase/record.mjs          # films the interface: store setup hand dual phone
node scripts/showcase/render.mjs stills   # a review still of every scene
node scripts/showcase/render.mjs draft    # the whole film, small and rough
node scripts/showcase/render.mjs film     # master, README version, poster and sound
```

Everything lands in `build-showcase/` (not in git; `ROMORA_SHOWCASE_DIR` moves it): `takes/`,
`stills/`, and `out/` with `romora-showcase.mp4` (1920x1080, 60 fps, H.264),
`romora-showcase-readme.mp4` (under 10 MB) and `poster.png`. ffmpeg with libx264 is needed (`FFMPEG`
points to one), and a Chromium (`ROMORA_TEST_CHROMIUM`). `PARTS` sets how many pages draw at once,
`POSTER` the poster's second, `QUALITY` the samples a frame (4 for the master). The film
is 25 seconds, drawn one second at a time; a render that stops goes on from the last finished second.

The logo, wordmark, colours and fonts are in `docs/brand/` (`STYLE.md`), for this film and later ones.

| File | What it does |
|---|---|
| `record.mjs` | The takes: which device, which buttons, how long. Change one, then record it by name. |
| `recorder.mjs` | Steps the page's clock 1/60 s at a time and saves each frame at 2x, so nothing stutters. |
| `film/film.js` | The film as a function of time: scenes, camera, captions, the green square, sound cues. |
| `film/devices.js` | The devices, modelled in three.js. Buttons light up from the presses in the take. |
| `film/stage.js` | The room: lights, reflections, glow and motion blur. |
| `sound.mjs` | The music and the six clicks, synthesised. |

Three things aren't a straight recording: setting up The Wind Waker HD is sped up to one second; the
game's artwork stands for the running game; and the upper screen of the two-screen handheld is
Android's own (`src-tauri/android/SecondScreen.kt`), so it is laid out from what Romora sends it.
