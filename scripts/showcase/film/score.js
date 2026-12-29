// The one clock of the film and its music: 120 beats a minute, swung, four beats a bar. The film puts
// what is seen on these moments, and sound.mjs plays its groove and its accents on them.
export const LENGTH = 33, BEAT = 0.5;
/** Beats to seconds. A swung off-beat is two thirds of the way: `.67`. */
export const at = (beat) => (Math.floor(beat) + (beat % 1 > 0.6 && beat % 1 < 0.7 ? 2 / 3 : beat % 1)) * BEAT;
const all = (...beats) => beats.map(at);
export const AT = {
  // The library, three covers a swung eighth.
  lands: Array.from({ length: 24 }, (_, i) => { const n = Math.floor(i / 3); return at(3 + (n >> 1) + (n % 2 ? 0.67 : 0)) + (i % 3) * 0.035; }),
  walk: all(8, 8.67, 9, 9.67, 10, 10.67), open: at(11.67),     // to the game, and into it
  ways: at(14), choose: at(16),                                // port or emulator?
  steps: all(16, 18, 20), done: all(17.67, 19.67, 21.67),      // game, port, save
  play: at(24),
  closed: at(28), leaves: at(28.67), home: at(31),             // the save, on to the next device
  handPlay: at(33),
  store: at(39), browse: all(40, 41, 41.67, 42.67, 44, 45, 45.67),
  devices: all(48, 49, 50, 51),
  r: at(54.67), logo: at(56), letters: all(56.67, 57, 57.67, 58, 58.67),
};
