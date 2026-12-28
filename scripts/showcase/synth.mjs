// The synthesiser that plays the film's music (sound.mjs), and its mix. Stereo, 48 kHz; no recordings.
import { writeFileSync } from "node:fs";
import { AT, at, LENGTH } from "./film/score.js";
export { AT, at, LENGTH };
export const R = 48000, N = LENGTH * R;
export const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x)), mix = (a, b, k) => a + (b - a) * k, hz = (m) => 440 * 2 ** ((m - 69) / 12);
export const smooth = (k) => { k = clamp(k); return k * k * (3 - 2 * k); };
let seed = 11; export const rnd = () => ((seed = (seed * 16807) % 2147483647) / 1073741823.5 - 1);
const bus = () => [new Float32Array(N), new Float32Array(N)];
export const B = { drums: bus(), music: bus(), bass: bus(), fx: bus(), room: bus(), echo: bus() };
class SVF { constructor() { this.l = this.b = 0; } run(x, f, q = 0.7) { const g = Math.tan(Math.PI * Math.min(f, 19000) / R), k = 1 / q, h = (x - (g + k) * this.b - this.l) / (1 + g * (g + k)), b = this.b + g * h, l = this.l + g * b; this.b = b + g * h; this.l = l + g * b; this.hp = h; this.bp = b; return l; } }
export const blep = (p, d) => (p < d ? ((p /= d), p + p - p * p - 1) : p > 1 - d ? ((p = (p - 1) / d), p * p + p + p + 1) : 0);
const pans = (p) => [Math.cos((p + 1) * Math.PI / 4) * 1.414, Math.sin((p + 1) * Math.PI / 4) * 1.414];
/** Renders `len` seconds of `fn(i, seconds) → [l, r]` onto a bus, with sends to the room and the echo. */
export function put(to, t, len, fn, { room = 0, echo = 0 } = {}) {
  const a = Math.max(0, Math.round(t * R)), n = Math.min(N - a, Math.round(len * R)), [L, Q] = B[to];
  for (let i = 0; i < n; i++) { const [l, r] = fn(i, i / R), e = clamp((n - i) / 300); L[a + i] += l * e; Q[a + i] += r * e; if (room) { B.room[0][a + i] += l * room * e; B.room[1][a + i] += r * room * e; } if (echo) { B.echo[0][a + i] += l * echo * e; B.echo[1][a + i] += r * echo * e; } }
}
/** A stack of detuned saws through a moving low-pass. `cut(t)` gives the cutoff in Hz. */
export function saws(t, m, len, { g = 0.1, a = 0.005, rel = 0.15, cut = () => 4000, q = 0.8, voices = 5, det = 0.12, width = 0.8, pan = 0, sub = 0, to = "music", room = 0.2, echo = 0, hp = 0 } = {}) {
  const v = Array.from({ length: voices }, (_, i) => { const x = voices > 1 ? i / (voices - 1) * 2 - 1 : 0; return { p: (rnd() + 1) / 2, d: hz(m + x * det + 0.01 * rnd()) / R, s: pans(clamp(pan + x * width, -1, 1)) }; });
  const fl = new SVF(), fr = new SVF(), hl = new SVF(), hr = new SVF(), k = g / Math.sqrt(voices); let sp = 0, f = 0;
  put(to, t, len + rel * 3, (i, s) => {
    let l = 0, r = 0;
    for (const o of v) { o.p += o.d; if (o.p >= 1) o.p -= 1; const x = 2 * o.p - 1 - blep(o.p, o.d); l += x * o.s[0]; r += x * o.s[1]; }
    if (sub) { sp += hz(m - 12) / R; const x = Math.sin(sp * 2 * Math.PI) * sub * Math.sqrt(voices); l += x; r += x; }
    if (i % 16 === 0) f = cut(s, t + s);
    const e = clamp(s / a) * (s < len ? 1 : Math.exp(-(s - len) / rel)) * k;
    l = fl.run(l, f, q); r = fr.run(r, f, q); if (hp) { hl.run(l, hp); l = hl.hp; hr.run(r, hp); r = hr.hp; }
    return [l * e, r * e];
  }, { room, echo });
}
/** A plucked note: bright for a moment, then round. */
export const pluck = (t, m, { g = 0.12, bright = 3500, dark = 350, decay = 0.09, len = 0.28, voices = 2, det = 0.07, width = 0.5, pan = 0, room = 0.25, echo = 0.25, to = "music" } = {}) =>
  saws(t, m, 0.03, { g, a: 0.002, rel: len / 3, voices, det, width, pan, cut: (s) => dark + bright * Math.exp(-s / decay), q: 1.1, room, echo, to });
export function bass(t, m, len, { g = 0.3, bright = 500, dark = 160, decay = 0.09, grit = 0.35, rel = 0.03 } = {}) {
  const d = hz(m) / R, lp = new SVF(); let p = 0, f = 0;
  put("bass", t, len + rel * 4, (i, s) => { p += d; if (p >= 1) p -= 1; if (i % 8 === 0) f = dark + bright * Math.exp(-s / decay); const x = lp.run(2 * p - 1 - blep(p, d), f, 1) * grit * 1.6 + Math.sin(2 * Math.PI * p) * 0.8, e = clamp(s / 0.004) * (s < len ? 1 : Math.exp(-(s - len) / rel)) * g, y = Math.tanh(x * 1.3) * e; return [y, y]; });
}
// ── Drums ──
export const kicks = [];
export function kick(t, { g = 0.8, low = 47, top = 130, len = 0.28, click = 0.25, pump = 1 } = {}) {
  let p = 0; if (pump) kicks.push([t, pump]);
  put("drums", t, len * 2.2, (i, s) => { p += (low + top * Math.exp(-s / 0.028) + 380 * Math.exp(-s / 0.004)) / R; const x = Math.tanh(1.5 * Math.sin(2 * Math.PI * p)) * Math.exp(-((s / len) ** 1.6)) * g + click * g * rnd() * Math.exp(-s / 0.0025); return [x, x]; });
}
export function noise(t, { g = 0.2, len = 0.1, hp = 7000, lp = 16000, q = 0.7, pan = 0, a = 0.0005, room = 0.05, to = "drums", env } = {}) {
  const f = [new SVF(), new SVF()], h = [new SVF(), new SVF()], s2 = pans(pan), n = env ? len : len * 6;
  put(to, t, n, (i, s) => { const e = (env ? env(s / len) : clamp(s / a) * Math.exp(-s / len)) * g, H = typeof hp === "function" ? hp(s / len) : hp, P = typeof lp === "function" ? lp(s / len) : lp; return [0, 1].map((c) => { h[c].run(rnd(), H, q); return f[c].run(h[c].hp, P, q) * e * s2[c]; }); }, { room });
}
export const hat = (t, g = 0.1, pan = 0.15) => noise(t, { g, len: 0.022, hp: 8500, pan });
export const open = (t, g = 0.1) => noise(t, { g, len: 0.075, hp: 7500, pan: -0.1, room: 0.08 });
export function clap(t, g = 0.3, room = 0.35) { for (const [d, k] of [[0, 0.5], [0.009, 0.6], [0.018, 0.5]]) noise(t + d, { g: g * k, len: 0.006, hp: 900, lp: 6500, room }); noise(t + 0.024, { g: g * 0.8, len: 0.055, hp: 1000, lp: 7000, room }); }

// ── The mix ──
function room([l, r], size = 1, damp = 0.35, decay = 0.8) {
  const out = bus(), D = [1557, 1867, 2131, 2393, 2741, 3079, 3323, 3671].map((d) => Math.round(d * size)), buf = D.map((d) => new Float32Array(d)), low = new Float64Array(8), y = new Float64Array(8), pre = Math.round(0.018 * R);
  for (let i = 0; i < N; i++) {
    let sum = 0; for (let k = 0; k < 8; k++) { const v = buf[k][i % D[k]]; low[k] += (v - low[k]) * (1 - damp); y[k] = low[k]; sum += y[k]; }
    const a = i >= pre ? l[i - pre] : 0, b = i >= pre ? r[i - pre] : 0;
    for (let k = 0; k < 8; k++) buf[k][i % D[k]] = (k % 2 ? b : a) * 0.5 + (y[k] - sum / 4) * decay;
    out[0][i] = (y[0] + y[2] - y[4] + y[6]) * 0.6; out[1][i] = (y[1] - y[3] + y[5] + y[7]) * 0.6;
  }
  return out;
}
/** The echo comes a swung beat and then a beat later, from side to side, so it stays on the film's grid. */
function echoes([l, r], fb = 0.42) { const d = Math.round(R / 3), out = bus(), f = [new SVF(), new SVF()], h = [new SVF(), new SVF()]; for (let i = d; i < N; i++) { const a = f[0].run((l[i - d] + r[i - d]) * 0.5 + out[1][i - d] * fb, 3200), b = f[1].run(out[0][i - d], 3200); h[0].run(a, 300); h[1].run(b, 300); out[0][i] = h[0].hp; out[1][i] = h[1].hp; } return out; }
export function master(file, { duck = 0.5, hold = 0.24, size = 1, decay = 0.8, wet = 0.5, loud = 0.16, levels = {} } = {}) {
  const pump = new Float32Array(N).fill(1);
  for (const [t, k] of kicks) { const a = Math.round(t * R); for (let i = 0; i < hold * 1.6 * R && a + i < N; i++) { const s = i / R; pump[a + i] = Math.min(pump[a + i], 1 - duck * k * (s < 0.008 ? s / 0.008 : 1 - smooth((s - 0.008) / hold))); } }
  const E = echoes(B.echo); for (const c of [0, 1]) for (let i = 0; i < N; i++) B.room[c][i] += E[c][i] * 0.25;
  const W = room(B.room, size, 0.35, decay), out = bus(), v = { drums: 0.62, music: 1.9, bass: 0.42, fx: 0.7, air: 0.6, ...levels };
  const hp = [new SVF(), new SVF()], air = [new SVF(), new SVF()]; let env = 0;
  for (let i = 0; i < N; i++) {
    const p = pump[i], up = mix(1.35, 1, smooth((i / R - 1) / 3)), x = [0, 1].map((c) => { hp[c].run(B.drums[c][i] * v.drums + B.fx[c][i] * v.fx + (B.music[c][i] + E[c][i] * 0.8) * v.music * up * p + B.bass[c][i] * v.bass * mix(1, p, 0.85) + W[c][i] * wet * v.music * up * mix(1, p, 0.6), 32); const y = hp[c].hp; air[c].run(y, 2200, 0.6); return y + v.air * air[c].hp; });
    // One slow, gentle hand on the level of the whole.
    const lvl = Math.max(Math.abs(x[0]), Math.abs(x[1])); env += (lvl - env) * (lvl > env ? 0.002 : 0.00006); const g = env > 0.35 ? (0.35 / env) ** 0.45 : 1;
    const T = i / R, f = T < 8 ? 0.68 : T < 11.95 ? mix(0.68, 0.82, (T - 8) / 3.95) : T < 14 ? 1 : T < 14.3 ? mix(1, 0.7, (T - 14) / 0.3) : T < 16.45 ? mix(0.7, 0.8, (T - 14.3) / 2.15) : 1;
    out[0][i] = x[0] * g * f; out[1][i] = x[1] * g * f;
  }
  let s = 0, n = 0; for (let i = 0; i < N; i += 7) { const e = (out[0][i] ** 2 + out[1][i] ** 2) / 2; if (e > 1e-5) { s += e; n++; } }
  const G = loud / Math.sqrt(s / n), data = Buffer.alloc(44 + N * 4);
  for (let i = 0; i < N; i++) { const fade = smooth((LENGTH - i / R) / 1.6); for (const c of [0, 1]) data.writeInt16LE(Math.round(Math.tanh(out[c][i] * G * 1.15) * 0.82 * fade * 32767), 44 + i * 4 + c * 2); }
  data.write("RIFF", 0); data.writeUInt32LE(36 + N * 4, 4); data.write("WAVEfmt ", 8); data.writeUInt32LE(16, 16); data.writeUInt16LE(1, 20); data.writeUInt16LE(2, 22); data.writeUInt32LE(R, 24); data.writeUInt32LE(R * 4, 28); data.writeUInt16LE(4, 32); data.writeUInt16LE(16, 34); data.write("data", 36); data.writeUInt32LE(N * 4, 40);
  writeFileSync(file, data);
}
// ── The chords, and where the camera moves ──
const c = (root, ...keys) => ({ root, keys });
const F = c(41, 57, 60, 64, 67), G = c(43, 59, 62, 64, 69), Am = c(45, 57, 60, 64, 71), Em = c(40, 55, 59, 62, 67), C = c(36, 55, 60, 62, 64), Dm = c(38, 57, 60, 64, 65);
/** One chord a bar: it asks until Play, answers there, and comes home with the name. */
export const BARS = [F, G, Am, Em, F, G, Am, F, C, G, Am, F, Dm, G, C, C, C];
/** One quick soft swish, always the same: only where the camera sweeps to a new scene, loudest on its
 * fastest frame, going the way the picture goes. `size` follows how far the camera travels. */
export function swishes(g = 1) {
  for (const [peak, dir, size] of [[8.1, 1, 0.6], [11.57, -1, 0.65], [14.28, -1, 0.65], [15.85, -1, 0.75], [19.02, 1, 1.2], [23.57, -1, 0.95], [27.94, -1, 0.85]]) {
    const len = 0.52, from = peak - len * 0.5, f = [new SVF(), new SVF()], h = [new SVF(), new SVF()], air = new SVF();
    put("fx", from, len, (i, s) => { const k = s / len, e = Math.sin(Math.PI * k) ** 3 * g * size, top = 700 + 4200 * Math.sin(Math.PI * k) ** 2, p = dir * (k * 2 - 1) * 0.7, x = rnd(), [l, r] = pans(p), y = f[0].run(x, top, 0.8), z = f[1].run(y, top * 1.3, 0.6); h[0].run(z, 420, 0.7); return [h[0].hp * e * l, h[0].hp * e * r]; }, { room: 0.18 });
  }
}
