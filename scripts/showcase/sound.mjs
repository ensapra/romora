// The film's music: one glossy, shuffled electronic piece, made here from nothing (synth.mjs plays it),
// on the film's own clock (film/score.js). The only effect is one soft swish, always the same, where
// the camera sweeps to a new scene and where the green dot reaches the r.
import { AT, at, BARS, bass, clap, hat, kick, master, mix, open, pluck, saws, smooth, swishes } from "./synth.mjs";
const third = (b, k) => (b + k / 3) * 0.5;
const drop = (b) => (b >= 24 && b < 28) || (b >= 32 && b < 56);
// How open the sequence is, over the film.
const bright = (t) => t < 4 ? mix(500, 2600, smooth(t / 3.6)) : t < 8 ? 1700 : t < 12 ? mix(1500, 5200, ((t - 8) / 4) ** 2) : t < 14 ? 4600 : t < 16.5 ? mix(900, 4200, smooth((t - 14.2) / 2.3)) : t < 27 ? 4200 : 1500;
const ORDER = [0, 1, 2, 3, 2, 1, 0, 1, 2, 3, 2, 1]; // up and down, the same in every bar

/** Writes the whole soundtrack to a WAV file. */
export function writeSound(file) {
  for (let n = 0; n < 14; n++) { const { root, keys } = BARS[n], b0 = n * 4;
    // The sequence: twelve notes a bar, the accents on the beat and on the swung eighth.
    for (let k = 0; k < 12; k++) { const b = b0 + Math.floor(k / 3), t = third(b0, k); const acc = [1, 0.45, 0.8][k % 3]; pluck(t, keys[ORDER[k]], { g: 0.17 * acc * (t < 1 ? 0.6 + 0.4 * t : 1) * (drop(b) ? 0.85 : 1), bright: bright(t), dark: 260, pan: 0, len: 0.3, echo: 0.3 }); }
    // The pad behind it.
    const end = 2; for (const m of keys) saws(b0 * 0.5, m, end - 0.05, { g: 0.05, a: n % 14 ? 0.12 : 0.8, rel: 0.25, voices: 5, det: 0.13, room: 0.35, hp: 180, cut: (_, t) => 350 + bright(t) * (drop(b0) || b0 === 32 ? 0.75 : 0.3) });
    // The bass gallops with the shuffle once there is something to run for.
    if (n >= 2 && n !== 7) for (let q = 0; q < 4; q++) { const b = b0 + q; if (b < 0) continue; const full = b >= 24; bass(at(b), root, 0.24, { g: full ? 0.42 : 0.3, bright: full ? 750 : 260 }); bass(at(b + 0.67), q === 3 ? root + 12 : root, 0.12, { g: full ? 0.34 : 0.2, bright: full ? 900 : 260 }); }
    else if (n === 7) bass(at(28), root, 1.8, { g: 0.26, bright: 0, rel: 0.2 });
  }
  for (let b = 8; b < 56; b++) { const full = drop(b), rest = b >= 28 && b < 32; if (rest) continue;
    kick(at(b), { g: full ? 0.95 : b < 16 ? 0.62 : 0.75, pump: full ? 1 : 0.7 });
    if (b % 2 && b >= 16) clap(at(b), full ? 0.34 : 0.2);
    hat(at(b + 0.67), full ? 0.13 : 0.07); if (full) { open(at(b + 0.67), 0.055); hat(at(b), 0.05, -0.2); hat(third(b, 1), 0.035, 0.3); } }
  // Big chords where the picture opens up.
  const stack = (t, keys, len, g = 0.075) => { for (const m of keys) for (const o of [0, 12]) saws(t, m + o, len, { g: o ? g * 0.7 : g, a: 0.004, rel: 0.2, voices: 7, det: 0.2, width: 1, room: 0.3, hp: 160, cut: (s) => 1400 + 5200 * Math.exp(-s / 0.35) }); };
  stack(AT.play, BARS[6].keys, 1.9); stack(at(32), BARS[8].keys, 1.9); for (const n of [7, 9, 10, 11, 12, 13].slice(1)) stack(at(n * 4), BARS[n].keys, 0.75, 0.05), stack(at(n * 4 + 1.67), BARS[n].keys, 0.25, 0.05);
  // A hook over the second half.
  for (const [b, m, l] of [[24, 76, 1], [25, 72, 0.6], [25.67, 71, 0.6], [26.67, 69, 1.2], [36, 74, 1], [37, 71, 0.6], [37.67, 69, 0.6], [38.67, 67, 1.2], [40, 76, 1], [41, 72, 0.6], [41.67, 71, 0.6], [42.67, 69, 1], [44, 72, 0.6], [44.67, 74, 0.6], [45.67, 76, 1.4]]) saws(at(b), m, l * 0.42, { g: 0.12, a: 0.006, rel: 0.12, voices: 3, det: 0.08, width: 0.4, cut: (s) => 900 + 3800 * Math.exp(-s / 0.3), room: 0.35, echo: 0.35 });
  for (const m of [48, 55, 60, 64, 67, 74]) saws(AT.logo, m, 2.8, { g: 0.08, a: 0.005, rel: 0.7, voices: 7, det: 0.16, width: 1, room: 0.5, hp: 90, cut: (s) => 500 + 4500 * Math.exp(-s / 0.9) }); bass(AT.logo, 36, 2.6, { g: 0.34, bright: 200, rel: 0.4 }); kick(AT.logo);
  swishes(0.5);
  master(file, { duck: 0.55, hold: 0.26, wet: 0.5, decay: 0.78 });
}
