// The film's sound, made here from sine waves so nothing needs a licence: a slow pad of four
// chords, a few soft notes, and one quiet sound for each thing that matters.
import { writeFile } from "node:fs/promises";

const RATE = 48_000;
const hz = (midi) => 440 * 2 ** ((midi - 69) / 12);
const env = (t, a, len, r) => (t < 0 || t > len ? 0 : Math.min(1, t / a) * Math.min(1, (len - t) / r));
const ease = (x) => x * x * (3 - 2 * x);

export async function writeSound(file, seconds, cues) {
  const n = Math.round(seconds * RATE), dry = [new Float32Array(n), new Float32Array(n)];
  const add = (at, len, pan, fn) => {
    const from = Math.max(0, Math.round(at * RATE)), to = Math.min(n, Math.round((at + len) * RATE));
    const l = Math.cos(((pan + 1) * Math.PI) / 4), r = Math.sin(((pan + 1) * Math.PI) / 4);
    for (let i = from; i < to; i++) { const v = fn(i / RATE - at); dry[0][i] += v * l; dry[1][i] += v * r; }
  };
  // Pad: D, B minor, G, A, slowly crossing. Each voice is two sines a hair apart, with a soft octave.
  const chords = [[38, 57, 62, 66, 69], [35, 57, 62, 66, 74], [43, 55, 62, 67, 71], [45, 57, 61, 64, 71], [38, 57, 62, 66, 69]];
  const bar = seconds / 5;
  chords.forEach((c, i) => c.forEach((m, v) => {
    const f = hz(m), len = bar + 3.2, gain = v ? 0.03 : 0.05, pan = v ? (v % 2 ? -0.45 : 0.45) : 0;
    add(i * bar - 0.4, len, pan, (t) => {
      const e = ease(env(t, 1.6, len, 3)), slow = 1 + 0.16 * Math.sin(t * 0.7 + v);
      return e * gain * slow * (Math.sin(2 * Math.PI * f * t) + Math.sin(2 * Math.PI * f * 1.0018 * t + v) + 0.18 * Math.sin(2 * Math.PI * 2 * f * t));
    });
  }));
  // A few notes, far apart.
  const note = (at, m, pan, gain = 0.05) => add(at, 4, pan, (t) => gain * Math.min(1, t / 0.012) * Math.exp(-t * 1.5) * (Math.sin(2 * Math.PI * hz(m) * t) + 0.22 * Math.exp(-t * 3) * Math.sin(2 * Math.PI * hz(m) * 2 * t)));
  for (const [at, m, pan] of [[1.1, 78, 0.2], [3.1, 81, -0.3], [5.2, 74, 0.3], [8.0, 78, -0.2], [11.0, 81, 0.3], [14.0, 83, -0.3], [15.9, 79, 0.25], [18.4, 74, -0.25], [20.1, 76, 0.3], [21.4, 81, -0.2]]) note(at, m, pan);
  // The things that matter.
  const tap = (at, f, gain) => add(at, 0.16, 0, (t) => gain * Math.min(1, t / 0.0015) * Math.exp(-t * 46) * (Math.sin(2 * Math.PI * f * t) + 0.35 * Math.sin(2 * Math.PI * f * 2.7 * t)));
  for (const { at, kind } of cues) {
    if (kind === "open") tap(at, 620, 0.1);
    if (kind === "play") { tap(at, 520, 0.12); tap(at + 0.075, 780, 0.1); }
    if (kind === "land") { tap(at, 420, 0.13); note(at + 0.02, 74, 0.3, 0.06); note(at + 0.1, 81, 0.3, 0.05); }
    if (kind === "logo") { tap(at, 560, 0.09); note(at, 74, -0.1, 0.07); note(at + 0.09, 78, 0.1, 0.06); note(at + 0.18, 81, 0, 0.05); }
  }
  const wet = reverb(dry, n);
  let peak = 0;
  for (const c of wet) for (const v of c) peak = Math.max(peak, Math.abs(v));
  const data = Buffer.alloc(n * 4);
  for (let i = 0; i < n; i++) {
    const t = i / RATE, fade = ease(Math.min(1, t / 0.6)) * ease(Math.max(0, Math.min(1, (seconds - t) / 1.4)));
    for (const c of [0, 1]) data.writeInt16LE(Math.round(Math.max(-1, Math.min(1, (wet[c][i] / peak) * 0.5 * fade)) * 32767), i * 4 + c * 2);
  }
  const head = Buffer.alloc(44);
  head.write("RIFF", 0); head.writeUInt32LE(36 + data.length, 4); head.write("WAVEfmt ", 8); head.writeUInt32LE(16, 16); head.writeUInt16LE(1, 20); head.writeUInt16LE(2, 22);
  head.writeUInt32LE(RATE, 24); head.writeUInt32LE(RATE * 4, 28); head.writeUInt16LE(4, 32); head.writeUInt16LE(16, 34); head.write("data", 36); head.writeUInt32LE(data.length, 40);
  await writeFile(file, Buffer.concat([head, data]));
}

/** A soft room: four combs and two all-passes a side (Schroeder), with the highs rolled off. */
function reverb(dry, n) {
  return dry.map((x, side) => {
    const out = new Float32Array(n), spread = side * 23;
    for (const [d, g] of [[1687, 0.8], [1601, 0.81], [2053, 0.78], [2251, 0.77]]) {
      const len = Math.round((d + spread) * (RATE / 44_100) * 1.4), buf = new Float32Array(len);
      let low = 0;
      for (let i = 0; i < n; i++) { const y = buf[i % len]; low = y * 0.6 + low * 0.4; buf[i % len] = x[i] + low * g; out[i] += y * 0.25; }
    }
    for (const d of [347, 113]) {
      const len = d + spread, buf = new Float32Array(len);
      for (let i = 0; i < n; i++) { const y = buf[i % len], v = out[i] + y * 0.5; buf[i % len] = v; out[i] = y - v * 0.5; }
    }
    for (let i = 0; i < n; i++) out[i] = x[i] * 0.72 + out[i] * 0.42;
    return out;
  });
}
