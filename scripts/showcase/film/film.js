// The film, as one function of time: `seek(t)` puts every device, caption and the green square
// where they are at `t` seconds. render.mjs walks it at 60 frames a second.
import { clamshell, handheld, monitor, phone, setRing } from "./devices.js";
import { AT, BEAT, LENGTH } from "./score.js";
import { background, camera, distance, expose, paint, scene, shoot, THREE, veil } from "./stage.js";


/** Renders to a frame at rest (more in motion); 1 for a quick draft. */
const quality = Number(new URLSearchParams(location.search).get("quality") ?? 4);
const FPS = 60;
const $ = (id) => document.getElementById(id);

// ── Motion ────────────────────────────────────────────────────────────────────────────────────
const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const mix = (a, b, k) => a + (b - a) * k;
const smooth = (k) => { k = clamp(k); return k < 0.5 ? 4 * k ** 3 : 1 - (-2 * k + 2) ** 3 / 2; };
/** The film's own move: away quickly, and a long soft stop. */
const swift = (k) => smooth(clamp(k) ** 0.68);
const out = (k) => 1 - (1 - clamp(k)) ** 4;
/** 0 before `a`, 1 after `b`, eased between. */
const span = (t, a, b, ease = smooth) => ease((t - a) / (b - a));
/** In at `a`, gone by `d`. */
const during = (t, a, b, c, d) => span(t, a, b) * (1 - span(t, c, d));
/** A value that rests on each key and moves smoothly between: [time, value], [from, to, value]… */
function along(t, keys) {
  let v = keys[0][1];
  for (const [a, b, to] of keys.slice(1)) v = Array.isArray(to) ? to.map((x, i) => mix(v[i], x, span(t, a, b, swift))) : mix(v, to, span(t, a, b, swift));
  return v;
}

// ── Recordings ────────────────────────────────────────────────────────────────────────────────
const takes = {};
async function load(name) {
  const res = await fetch(`/takes/${name}/take.json`);
  takes[name] = res.ok ? await res.json() : null;
}
const last = (take) => take.frames.length - 1;
const srcOf = (name, frame) => { const k = takes[name]; return k ? `/takes/${name}/${k.frames[clamp(Math.round(frame), 0, last(k))]}` : ""; };
const waits = [];
const pictures = new Map();
function image(src) {
  let img = pictures.get(src);
  if (!img) {
    img = new Image(); img.src = src;
    img.ready = img.decode();
    pictures.set(src, img);
    if (pictures.size > 24) pictures.delete(pictures.keys().next().value);
  }
  return img;
}
/** Puts a picture (an address, or a canvas) on one of a screen's two layers, "a" or "b". */
function show(screen, layer, src) {
  const now = `${layer}:${src.key ?? src}`;
  screen.shown ??= {}; screen.textures ??= new Map();
  if (!src || screen.shown[layer] === now) return;
  screen.shown[layer] = now;
  const put = (img) => {
    if (screen.shown[layer] !== now) return;
    const id = `${layer}${img.width}x${img.height}`;
    let map = screen.textures.get(id);
    if (!map) { map = new THREE.Texture(); map.anisotropy = 16; map.colorSpace = THREE.NoColorSpace; screen.textures.set(id, map); }
    map.image = img; map.needsUpdate = true;
    screen.uniforms[layer].value = map;
    // Cropped to the screen, never stretched.
    const k = screen.aspect / (img.width / img.height);
    screen.uniforms[layer === "a" ? "fitA" : "fitB"].value.set(Math.min(1, k), Math.min(1, 1 / k));
  };
  if (src.key) return put(src);
  const img = image(src);
  waits.push(img.ready.then(() => put(img)));
}
/** How far each button is pressed at a frame, with a soft release so a quick tap can be seen. */
function buttons(name, frame) {
  const down = {};
  let start = {};
  for (const e of takes[name]?.events ?? []) {
    if (e.down) { start[e.button] = e.frame; if (frame >= e.frame) down[e.button] = clamp((frame - e.frame + 1) / 2); }
    else if (frame >= e.frame) { const held = Math.max(e.frame, start[e.button] + 11); down[e.button] = frame < held ? 1 : 1 - smooth((frame - held) / 14); }
  }
  return down;
}

// ── The set ───────────────────────────────────────────────────────────────────────────────────
// Every device stands in one world, side by side, and one camera travels between them.
let mon, hand, dual, tel;
const V = (a) => new THREE.Vector3(...a);
/** Stands a device at `p`, turned by `r`, with a slow float so nothing is ever quite still. */
function stand(dev, t, p, r, scale = 1, float = 1) {
  const i = { mon: 0, hand: 1.7, dual: 3.1, tel: 4.6 }[dev.id];
  dev.root.visible = true;
  dev.root.position.set(p[0], p[1] + 0.07 * float * Math.sin(t * 0.9 + i), p[2]);
  dev.root.rotation.set(r[0] + 0.012 * float * Math.sin(t * 0.7 + i), r[1] + 0.022 * float * Math.sin(t * 0.55 + i * 2), r[2] + 0.006 * float * Math.sin(t * 0.8 + i));
  dev.root.scale.setScalar(scale);
}
/** Where the camera stands to have `point` at (atX, atY) of the frame, drawn at scale `s`. */
const seen = (point, s, atX = 960, atY = 415) => [point.x - (atX - 960) / (100 * s), point.y + (atY - 540) / (100 * s), point.z + distance(s)];
const on = (dev, x, y, s, atX, atY) => () => seen(dev.screen.point(x, y), s, atX, atY);
/** The camera's path: [from, to, shot]: it leaves the last shot at `from` and is on the next at `to`. */
function travel(t, path) {
  let v = path[0]();
  for (const [a, b, shot] of path.slice(1)) { const k = span(t, a, b, swift); if (k > 0) v = shot().map((x, i) => mix(v[i], x, k)); }
  return v;
}

// ── Things that fly ───────────────────────────────────────────────────────────────────────────
/** A flat rounded rectangle in the world: a colour, an outline (`ring` 1), or a picture cropped to it. */
function patch(order, map = null) {
  const m = new THREE.Mesh(new THREE.PlaneGeometry(1, 1), new THREE.ShaderMaterial({
    transparent: true, depthTest: !!map, depthWrite: !!map, toneMapped: false, side: THREE.DoubleSide,
    uniforms: { map: { value: map }, has: { value: map ? 1 : 0 }, fit: { value: new THREE.Vector2(1, 1) }, color: { value: V(GREEN) }, size: { value: new THREE.Vector2(1, 1) }, r: { value: 0.1 }, ring: { value: 0 }, stroke: { value: 0.05 }, alpha: { value: 1 }, lit: { value: 1 }, shine: { value: -1 } },
    vertexShader: "varying vec2 p, v; uniform vec2 size; void main(){ p = position.xy * (size + .2); v = p / size + .5; gl_Position = projectionMatrix * modelViewMatrix * vec4(p, 0., 1.); }",
    fragmentShader: `varying vec2 p, v; uniform sampler2D map; uniform vec3 color; uniform vec2 size, fit; uniform float has, r, ring, stroke, alpha, lit, shine;
      void main(){ vec2 q = abs(p) - size * .5 + r; float d = length(max(q, 0.)) + min(max(q.x, q.y), 0.) - r, w = fwidth(d);
        float body = 1. - smoothstep(-w * .5, w * .5, d), hole = 1. - smoothstep(-w * .5, w * .5, d + stroke), a = alpha * body * (1. - ring * hole);
        vec3 c = color;
        if (has > .5) { c = texture2D(map, (v - .5) * fit + .5).rgb * lit; float s = v.x + v.y * .5 - shine; c += .3 * exp(-s * s * 40.) + .12 * (1. - smoothstep(0., .05, -d)); }
        if (a < .01) discard; gl_FragColor = vec4(c, a); }`,
  }));
  m.renderOrder = order; m.frustumCulled = false; m.visible = false; scene.add(m);
  return m;
}
const GREEN = [61 / 255, 220 / 255, 132 / 255];
/** Lays a patch at a place: { p, q, w, h, r }. */
function lay(m, { p, q, w, h, r, ring = 0 }, { alpha = 1, lit = 1, shine = -1, stroke = 0.05 } = {}) {
  m.visible = alpha > 0.01 && w > 0.01;
  m.position.copy(p); m.quaternion.copy(q);
  const u = m.material.uniforms; u.size.value.set(w, h); u.r.value = Math.min(r, w / 2, h / 2); u.ring.value = ring; u.alpha.value = alpha; u.lit.value = lit; u.shine.value = shine; u.stroke.value = stroke;
  if (m.ratio) { const k = w / h / m.ratio; u.fit.value.set(Math.min(1, k), Math.min(1, 1 / k)); }
}
const between = (a, b, k) => ({ p: a.p.clone().lerp(b.p, k), q: a.q.clone().slerp(b.q, k), w: mix(a.w, b.w, k), h: mix(a.h, b.h, k), r: mix(a.r, b.r, k) });
const place = (p, r, w, h) => ({ p: V(p), q: new THREE.Quaternion().setFromEuler(new THREE.Euler(...r)), w, h, r: 0.16 });
/** A box of the frame, as a place in the world in front of the camera. */
const onFrame = (x, y, w, h) => ({ p: new THREE.Vector3(camera.position.x + (x - 960) / 100, camera.position.y - (y - 540) / 100, camera.position.z - distance(1)), q: new THREE.Quaternion(), w: w / 100, h: h / 100, r: 0.14 });
/** A box of a screen, `g` pixels larger. */
function onScreen(screen, box, g = 0, up = 0.03) {
  const u = screen.unit * screen.group.getWorldScale(new THREE.Vector3()).x;
  return { p: screen.point(box.x + box.w / 2, box.y + box.h / 2, up), q: screen.group.getWorldQuaternion(new THREE.Quaternion()), w: (box.w + 2 * g) * u, h: (box.h + 2 * g) * u, r: (12 + g) * u };
}
/** The way from one place to another in an arc towards the camera, turning once as it goes when `spin`. */
function flight(a, b, k, lift = 2, spin = 0) {
  const at = between(a, b, k), e = Math.sin(k * Math.PI);
  at.p.z += e * lift; at.p.y += e * lift * 0.35;
  if (spin) at.q.multiply(new THREE.Quaternion().setFromEuler(new THREE.Euler(0, spin * Math.PI * 2 * k, 0)));
  return at;
}
const covers = [], holes = [], rings = [], trail = [], items = {};
async function textured(src, order) {
  const img = new Image(); img.src = src; await img.decode();
  // Half size is enough for a card, and kind to memory.
  const c = document.createElement("canvas"), k = Math.min(1, 640 / img.width); c.width = img.width * k; c.height = img.height * k; c.getContext("2d").drawImage(img, 0, 0, c.width, c.height);
  const map = new THREE.CanvasTexture(c); map.colorSpace = THREE.NoColorSpace; map.anisotropy = 8; map.generateMipmaps = true; map.minFilter = THREE.LinearMipmapLinearFilter;
  const m = patch(order, map); m.ratio = img.width / img.height;
  return m;
}
/** The save, as a thing: the icon Romora shows for it on a dark tile. */
function saveTile() {
  const c = document.createElement("canvas"); c.width = c.height = 512; const g = c.getContext("2d");
  const fill = g.createLinearGradient(0, 0, 0, 512); fill.addColorStop(0, "#5cf0a2"); fill.addColorStop(1, "#27b567"); g.fillStyle = fill; g.fillRect(0, 0, 512, 512);
  g.translate(76, 76); g.scale(15, 15); g.lineWidth = 1.9; g.lineCap = g.lineJoin = "round"; g.strokeStyle = "#07140d"; g.stroke(new Path2D("M5 4h11l3 3v13H5zM8 4v5h7V4M8 20v-6h8v6"));
  const map = new THREE.CanvasTexture(c); map.colorSpace = THREE.NoColorSpace; const m = patch(7, map); m.ratio = 1; return m;
}

// ── Words ─────────────────────────────────────────────────────────────────────────────────────
const CAPTIONS = [
  { in: 0.05, out: 1.7, text: "Your games, on RomM or local." },
  { in: 1.8, out: 3.75, text: "Romora brings them to you." },
  { in: 3.9, out: 5.6, text: "Pick a game." },
  { in: 6.5, out: 8.05, text: "Port or emulator? Your choice." },
  { in: AT.play, out: 13.9, text: "Press Play." },
  { in: 14.2, out: 16.35, text: "Your save syncs through RomM." },
  { in: AT.handPlay, out: 18.75, text: "Carry on where you left off." },
  { in: 19.5, out: 23.5, text: "Browse ports and emulators.", small: "Sources are Addons. You can build your own." },
  { in: 24.1, out: 26.95, text: "Windows. macOS. Linux. Android." },
];
/** One caption at a time; its words arrive softly, one after the other. */
function caption(t) {
  const c = CAPTIONS.find((c) => t >= c.in - 0.01 && t < c.out), box = $("captions");
  box.style.opacity = c ? 1 - span(t, c.out - 0.3, c.out) : 0;
  $("small").style.opacity = c?.small ? during(t, c.in + 0.7, c.in + 1.1, c.out - 0.3, c.out) : 0;
  if (!c) return;
  $("small").textContent = c.small ?? "";
  if (caption.now !== c) { caption.now = c; $("caption").replaceChildren(...c.text.split(" ").flatMap((w, i) => [i ? " " : "", Object.assign(document.createElement("span"), { textContent: w })])); }
  [...$("caption").children].forEach((e, i) => { const k = span(t, c.in + i * 0.06, c.in + i * 0.06 + 0.4, out); e.style.opacity = k; e.style.transform = `translateY(${(1 - k) * 20}px)`; });
}
/** What Romora gets before a game can start: the three steps, each done on a beat. */
function steps(t) {
  const box = $("steps"), k = during(t, 8, 8.4, 11.4, 11.75);
  box.style.opacity = k;
  if (k) [...box.children].forEach((e, i) => {
    const on = span(t, AT.steps[i], AT.steps[i] + 0.5, out), done = span(t, AT.done[i], AT.done[i] + 0.2, out);
    e.style.opacity = 0.2 + 0.8 * on; e.style.transform = `translateX(${(1 - on) * -14}px)`;
    e.querySelector("i").style.width = `${100 * span(t, AT.steps[i] + 0.2, AT.done[i], (x) => clamp(x))}%`;
    const tick = e.querySelector("svg"); tick.style.opacity = done; tick.style.transform = `scale(${mix(1.7, 1, done)})`;
  });
}

// ── The recordings, set to the music ──────────────────────────────────────────────────────────
/** Film time to a take's frame, through [time, frame] pairs. */
function warp(t, keys) {
  if (t <= keys[0][0]) return keys[0][1];
  for (let i = 1; i < keys.length; i++) if (t < keys[i][0]) { const [a, x] = keys[i - 1], [b, y] = keys[i]; return mix(x, y, (t - a) / (b - a)); }
  const [b, y] = keys.at(-1); return y + (t - b) * FPS;
}
const downs = (name) => takes[name].events.filter((e) => e.down);
const PLAN = {};
function plan() {
  const j = takes.journey, d = downs("journey"), y = d.findIndex((e) => e.button === "Y"), n = j.marks.steps.map((s) => ({ frame: s.frame, ...s.value }));
  const full = (i) => n.find((s) => s.levels[i] >= 99.5)?.frame ?? j.marks.ready.frame, a = j.marks.started.frame;
  const walk = d.slice(0, y).map((e, i) => [AT.walk[i], e.frame]);
  PLAN.journey = [[AT.walk[0] - 0.4, 6], ...walk, [AT.open, d[y].frame], [AT.ways, d[y + 1].frame], [AT.choose, d[y + 2].frame], [AT.choose + 0.25, a + 2],
    [AT.done[0], full(0)], [AT.steps[1] + 0.2, full(0) + 2], [AT.done[1], full(1)], [AT.steps[2] + 0.2, full(1) + 2], [AT.done[2], j.marks.ready.frame], [AT.play - 0.02, d[y + 3].frame - 1], [AT.play, d[y + 3].frame], [AT.closed - 0.4, j.marks.closed.frame - 1], [AT.closed - 0.3, j.marks.closed.frame]];
  const h = downs("hand").at(-1).frame; PLAN.hand = [[AT.home, h - 12], [AT.handPlay - 0.01, h - 1], [AT.handPlay, h]];
  // The Store: along its ports, then along its emulators, where it rests.
  const b = downs("browse"), rest = b[AT.browse.length - 1].frame + 16;
  PLAN.browse = [[AT.store - 0.5, 0], ...AT.browse.map((t, i) => [t, b[i].frame]), [AT.browse.at(-1) + 0.27, rest], [LENGTH, rest]];
  for (const name of ["play-monitor", "play-handheld"]) PLAN[name] = [[name === "play-monitor" ? AT.play : AT.handPlay, 0]];
}
const frameOf = (name, t) => warp(t, PLAN[name]);

// ── Light ─────────────────────────────────────────────────────────────────────────────────────
const G = [0.24, 0.86, 0.52], D = [0.03, 0.46, 0.33];
const GD = [...G, ...D], DG = [...D, ...G];
const HERO = `/picture?${encodeURIComponent("https://recompstore.com/media/pc-zeldawwhdrecomp-hero4k-a95a4009.jpg")}`;
/** The running game (docs/showcase.md), on the monitor and on the handheld. */
const game = (name, t) => (takes[name] ? srcOf(name, frameOf(name, t)) : HERO);
/** The colours a picture lights the room with: its left half's and its right half's. */
function colours(img) {
  const c = document.createElement("canvas"); c.width = 16; c.height = 9; const g = c.getContext("2d"); g.drawImage(img, 0, 0, 16, 9); const d = g.getImageData(0, 0, 16, 9).data;
  const side = (from) => { const s = [0, 0, 0]; for (let y = 0; y < 9; y++) for (let x = from; x < from + 8; x++) for (let i = 0; i < 3; i++) s[i] += d[(y * 16 + x) * 4 + i]; const top = Math.max(...s), low = Math.min(...s); return s.map((v) => 0.84 * ((v - low * 0.55) / (top - low * 0.55)) ** 1.3); };
  return [...side(0), ...side(8)];
}
let LIGHT;
/** A soft lift of the light, on the second and the fourth beat. */
const beat = (t) => (t >= AT.logo ? Math.exp(-(t - AT.logo) * 1.2) * 1.2 : t >= AT.lands[0] && t < AT.devices[0] && !(t > AT.closed && t < AT.home) ? 0.5 * Math.exp(-((t + BEAT) % (2 * BEAT)) * 4) * clamp(((t + BEAT) % (2 * BEAT)) / 0.05) : 0);

// ── The set, moment by moment ─────────────────────────────────────────────────────────────────
const RIG = { mon: [0, 0, 0], hand: [17.8, -0.3, 2], group: [60, 0, 0] };
const COVER = { x: 45, y: 325, w: 139, h: 120 }, WAY = { x: 237, y: 395, w: 487, h: 60 }, SAVE = { x: 756, y: 393, w: 488, h: 52 };
const group = (x, y, z) => [RIG.group[0] + x, RIG.group[1] + y, RIG.group[2] + z];

function set(t) {
  if (t < 18.4) stand(mon, t, [0, -8 * (1 - span(t, 0, 1.4, out)), 0], along(t, [[0, [0.02, 0.1, 0]], [1, 3.9, [0.02, -0.06, 0]], [4, 6, [0.02, 0.1, 0]], [7.8, 8.7, [0.02, -0.24, 0]], [8.7, 11.4, [0.02, -0.17, 0]], [11.3, 12.1, [0.02, 0.05, 0]], [12.1, 14, [0.02, -0.04, 0]], [14, 15, [0.02, 0.22, 0]]]));
  if (t > 13.6 && t < 20) {
    const away = span(t, 18.7, 19.6), a = AT.handPlay;
    stand(hand, t, [RIG.hand[0], RIG.hand[1] - 12 * (1 - span(t, 13.8, 14.9, out)) - 13 * away, RIG.hand[2]], along(t, [[0, [-0.12, -0.26, 0.03]], [15.4, 16.4, [-0.16, 0.14, -0.02]], [a - 0.2, a + 2, [-0.1, -0.05, 0]]]), along(t, [[0, 0.8], [15.4, 16.4, 1]]));
  }
  if (t >= 18.4 && t < 23.55) stand(mon, t, RIG.mon, along(t, [[0, [0.03, 0.26, 0]], [18.7, 19.8, [0.02, 0.1, 0]], [19.8, 23.6, [0.02, -0.08, 0]]]));
  if (t >= 23.1) {
    // Each settles on its beat.
    const at = (i, p, drop) => { const [x, y, z] = group(...p), k = span(t, AT.devices[i] - 0.45, AT.devices[i] + 0.2, out); return [x, y + drop * (1 - k), z]; }, slow = 0.035 * (t - 25);
    if (t >= 23.55) stand(mon, t, at(0, [-6.9, 3.2, -4], 5), [0.02, 0.3 - slow, 0]);
    stand(hand, t, at(1, [-6.6, -4.4, 2], -14), [-0.42, 0.26 - slow, 0], 0.7);
    stand(dual, t, at(2, [4.9, 0.3, 0], 18), [-0.14, -0.1 - slow, 0], 0.88); dual.hinge(0.955);
    stand(tel, t, at(3, [12.4, 0.2, 1], -18), [-0.05, -0.38 - slow, 0], 0.95);
    [hand, dual, tel].forEach((d, i) => { if (t < AT.devices[i + 1] - 0.43) d.root.visible = false; });
  }
  const wide = () => seen(V([9.6, 0, 1]), 0.56, 960, 430);
  shoot(...travel(t, [
    () => seen(new THREE.Vector3(0, 0.6, 0), 0.9, 960, 425),
    [0, 3.9, on(mon, 640, 372, 0.98, 960, 425)],
    [7.75, 8.7, on(mon, 640, 372, 0.84, 1305, 500)],
    [11.2, 12.05, on(mon, 640, 372, 1.0, 960, 425)],
    [14.05, 15, wide],
    [15.4, 16.4, on(hand, 480, 262, 0.98, 960, 440)],
    [18.65, 19.6, on(mon, 640, 372, 1.0, 960, 425)],
    [23.55, 23.56, () => seen(V(group(1.1, -0.4, 0)), 0.52, 960, 440)],
    [23.56, 27.3, () => seen(V(group(1.1, -0.4, 0)), 0.48, 960, 440)],
  ]));
  const f = Math.floor(t * FPS + 0.01) / FPS, w = along(f, LIGHT), k = 1 + 0.2 * beat(f);
  background.t.value = t;
  paint(w.slice(0, 3), w.slice(3));
  background.tint.value.multiplyScalar(k); background.tint2.value.multiplyScalar(k);
  const top = Math.max(...w.slice(0, 3)), up = 0.85 + 0.18 * beat(f); setRing(...w.slice(0, 3).map((v) => (0.2 + 0.8 * (v / top) ** 1.6) * up));
  background.shift.value.set((camera.position.x % 40) * 0.008, camera.position.y * 0.02);
  fly(t);
}

/** The games before they are in Romora: its library's own rows, large and loose in front of the screen. */
function wall(i, m, t) {
  const col = i % 8, row = Math.floor(i / 8), x = col - 3.5, w = Math.min(2.1, 2.25 * m.ratio), away = (n) => Math.sin(i * n);
  const c = camera.position, drift = 0.12 - 0.1 * t;
  return place([c.x + x * 2.24 + drift + 0.1 * away(3.1), c.y + 1.3 + (1 - row) * 2.5 + 0.12 * away(1.7) + 0.06 * Math.sin(t * 0.9 + i), c.z - distance(1) + 0.09 * x * x * 0.6 + 0.35 * away(5.3)], [0.03 * away(2.3), -0.055 * x + 0.03 * Math.sin(t * 0.7 + i), 0.02 * away(4.1)], w, w / m.ratio);
}

/** The covers, the save and the marks on the screens. */
function fly(t) {
  for (const m of [...covers, ...holes, ...rings, ...trail, ...Object.values(items)]) m.visible = false;
  if (t < 4.2) covers.forEach((m, i) => {
    const lands = AT.lands[i], box = takes.journey.marks.cards[0].value[i];
    if (t < lands + 0.12) lay(holes[i], onScreen(mon.screen, box, 2, 0.02), { alpha: 1 });
    if (t >= lands && t < lands + 0.7) lay(rings[i], { ...onScreen(mon.screen, box, 2 + 7 * span(t, lands, lands + 0.7, out)), ring: 1 }, { alpha: 0.8 * (1 - span(t, lands, lands + 0.7)) });
    if (t > lands + 0.2) return;
    const go = span(t, lands - 0.95, lands), k = span(t, lands + 0.03, lands + 0.2);
    lay(m, flight(wall(i, m, t), onScreen(mon.screen, box, 0, 0.05), go, 0.8), { alpha: (1 - k) * span(t, -0.4 + (i % 8) * 0.03, 0.2 + (i % 8) * 0.03), lit: mix(0.92, box.dim ? 0.55 : 1, go), shine: mix(-0.6, 2, span(t, 0.1 + (i % 8) * 0.08, 1.2 + (i % 8) * 0.08)) });
  });
  // The game, its port and its save, each to its own place in Romora.
  [["game", COVER, 350, 132, 184], ["port", WAY, 540, 150, 150], ["save", SAVE, 730, 132, 132]].forEach(([id, to, y, w, h], i) => {
    const from = AT.steps[i], k = span(t, from + 0.12, from + 0.82), round = id === "save";
    if (t > from && k < 1) { const a = onFrame(600, y, w * 1.3, h * 1.3), b = onScreen(mon.screen, { x: to.x + (i ? 8 : 0), y: to.y + (i ? 4 : 0), w: i ? 46 : to.w, h: i ? 46 : to.h }, 0, 0.08); if (round) { a.r = a.w / 2; b.r = b.w / 2; } lay(items[id], flight(a, b, k, 1.8), { alpha: span(t, from, from + 0.25), shine: mix(-0.6, 2, k) }); }
    const hit = AT.done[i], r = span(t, hit, hit + 0.8, out);
    if (t >= hit && r < 1) lay(rings[i], { ...onScreen(mon.screen, to, 4 + 10 * r), ring: 1 }, { alpha: 1 - r, stroke: 0.06 });
  });
  // The save, from one device to the next, with a trail of light.
  if (t > AT.leaves - 0.5 && t < AT.home + 0.6) {
    const q = new THREE.Quaternion(), a = { p: mon.screen.point(1010, 470, 0.6), q, w: 1.9, h: 1.9, r: 0.95 }, b = { p: hand.screen.point(480, 270, 0.4), q, w: 1.4, h: 1.4, r: 0.7 }, k = span(t, AT.leaves, AT.home), on = during(t, AT.leaves - 0.45, AT.leaves - 0.05, AT.home, AT.home + 0.2);
    trail.forEach((m, i) => { const back = span(t - (i + 1) * 0.035, AT.leaves, AT.home), s = 0.62 * (1 - i / trail.length), at = flight(a, b, back, 3); if (k - back > 0.004) lay(m, { p: at.p.add(new THREE.Vector3(0, 0, -0.3)), q, w: s, h: s, r: s / 2 }, { alpha: 0.4 * (1 - i / trail.length) ** 1.5 * on }); });
    lay(items.save, flight(a, b, k, 3), { alpha: on, shine: mix(-0.6, 2, k) });
    const r = span(t, AT.home, AT.home + 0.9, out);
    if (t >= AT.home && r < 1) { const e = onScreen(hand.screen, { x: 0, y: 0, w: 960, h: 540 }); lay(rings[1], { ...e, w: e.w + r * 1.2, h: e.h + r * 1.2, r: e.r + r * 0.5, ring: 1 }, { alpha: 1 - r, stroke: 0.08 }); }
  }
}

/** What is on every screen, and which buttons are down. */
function screens(t) {
  const m = mon.screen.uniforms; m.k.value = 0; m.zoomB.value = 1; m.lit.value = span(t, 0.5, 1.3);
  /** One picture into another, `k` of the way. */
  const cross = (a, b, k) => { show(mon.screen, "a", a); show(mon.screen, "b", b); m.k.value = k; };
  if (t < AT.closed + 0.6) { cross(srcOf("journey", frameOf("journey", t)), game("play-monitor", t), during(t, AT.play + 0.02, AT.play + 0.4, AT.closed, AT.closed + 0.5)); }
  else if (t < 18.7) show(mon.screen, "a", srcOf("journey", frameOf("journey", t)));
  else show(mon.screen, "a", srcOf("browse", frameOf("browse", t)));

  const u = hand.screen.uniforms, late = t > 22, h = late ? takes.hand.marks.first.frame : frameOf("hand", t), a = AT.handPlay;
  show(hand.screen, "a", srcOf("hand", h)); u.lit.value = span(t, AT.home - 0.03, AT.home + 0.6); u.k.value = 0;
  if (!late && t > a - 1) { show(hand.screen, "b", game("play-handheld", t)); u.k.value = span(t, a + 0.03, a + 0.45);  }
  hand.light(!late && t > AT.home ? buttons("hand", h) : {});
  if (t > 22) {
    const art = artAt(last(takes.dual)); show(dual.screen, "a", srcOf("dual", last(takes.dual))); upper("a", art.now, true); dual.light({});
    dual.screens.art.uniforms.k.value = 0; show(tel.screen, "a", srcOf("phone", 0));
  }
}

function artAt(frame) {
  const list = [];
  for (const { frame: at, value } of takes.dual.marks.art) if (value && (list.at(-1)?.value.title !== value.title || list.at(-1).value.wallpaper !== value.wallpaper)) list.push({ frame: at, value });
  const i = Math.max(0, list.findLastIndex((a) => a.frame <= frame));
  return { now: list[i]?.value, k: i ? clamp((frame - list[i].frame) / 17) : 1 };
}
/** The upper screen, laid out as src-tauri/android/SecondScreen.kt does, from what Romora sent. */
const uppers = new Map();
function upper(layer, game, full) {
  const key = `${game.id}${full}`;
  if (uppers.has(key)) return show(dual.screens.art, layer, uppers.get(key));
  waits.push((async () => {
    const c = Object.assign(document.createElement("canvas"), { width: 1920, height: 1080, key }), g = c.getContext("2d");
    g.fillStyle = "#101014"; g.fillRect(0, 0, 1920, 1080);
    if (full) { const i = image(`/picture?${encodeURIComponent(game.wallpaper)}`); await i.ready; const k = Math.max(1920 / i.width, 1080 / i.height); g.drawImage(i, 960 - (i.width * k) / 2, 540 - (i.height * k) / 2, i.width * k, i.height * k); }
    const shade = g.createLinearGradient(0, 720, 0, 1080); shade.addColorStop(0, "#10101400"); shade.addColorStop(1, "#101014e6"); g.fillStyle = shade; g.fillRect(0, 720, 1920, 360);
    g.fillStyle = "#fff"; g.font = "400 56px Android, sans-serif"; g.fillText(game.title, 56, 992);
    g.globalAlpha = 0.8; g.font = "400 28px Android, sans-serif"; g.fillText(game.line, 56, 1032);
    uppers.set(key, c);
    show(dual.screens.art, layer, c);
  })());
}


/** The mark: the r, then its green dot, which shoots in from the right and sticks to it on the last
 * chord; the other letters come out from beside it, one after the other. */
function lockup(t) {
  const box = $("logo"), r = span(t, AT.r - 0.3, AT.r + 0.3, out), hit = AT.logo, near = clamp((t - (hit - 0.42)) / 0.42);
  box.style.visibility = r ? "visible" : "hidden";
  if (!r) { $("end").style.opacity = 0; return; }
  // Alone, the mark stands in the middle; it makes room as the letters come.
  const room = span(t, AT.letters[0] - 0.25, AT.letters.at(-1) + 0.1, smooth), after = Math.max(0, t - hit), ring = t >= hit ? Math.exp(-after * 9) : 0;
  box.style.transform = `translateX(${(1 - room) * 411}px)`;
  const [stem, dot, ...rest] = lockup.parts;
  const shake = ring * Math.cos(after * 26);
  stem.style.opacity = r; stem.setAttribute("transform", `translate(${-2.2 * shake} ${(1 - r) * 5})`);
  // It comes from beyond the frame, drawn out by its speed, and squashes against the r.
  const far = 1 - near ** 1.6, sx = 1 - 0.3 * shake + (near < 1 ? 1.3 * near ** 0.6 : 0), sy = 1 + 0.2 * shake - (near < 1 ? 0.25 * near ** 0.6 : 0);
  dot.style.opacity = near > 0 ? 1 : 0;
  dot.setAttribute("transform", `translate(${40.5 - 2.2 * shake + 240 * far} 23) scale(${sx} ${sy}) translate(-40.5 -23)`);
  rest.forEach((e, i) => { const k = span(t, AT.letters[i] - 0.1, AT.letters[i] + 0.4, out); e.style.opacity = k; e.setAttribute("transform", `translate(${(1 - k) * -9} 0)`); });
  const small = span(t, AT.letters.at(-1) + 0.35, AT.letters.at(-1) + 0.9, out);
  $("end").style.opacity = small; $("end").style.transform = `translate(-50%, ${(1 - small) * 14}px)`;
}
/** docs/brand's own wordmark, taken apart into its r, its dot and its letters. Nothing is redrawn. */
function lettering(svg) {
  const [mark, word] = svg.children, [lines, bowl] = word.children, d = lines.getAttribute("d").match(/M[^M]+/g), NS = "http://www.w3.org/2000/svg";
  const letters = [[d[0]], [d[1], d[2]], [d[3]], [d[4]], [d[5]]].map((parts, i) => { const g = document.createElementNS(NS, "g"), p = lines.cloneNode(); p.setAttribute("d", parts.join("")); g.append(p); if (i === 4) g.append(bowl.cloneNode()); return g; });
  word.replaceChildren(...letters);
  lockup.parts = [mark.children[0], mark.children[1], ...letters];
}

const hideAll = () => { for (const d of [mon, hand, dual, tel]) d.root.visible = false; };
export async function seek(t) {
  waits.length = 0;
  hideAll(); set(t); screens(t); caption(t); steps(t); lockup(t);
  veil(Math.max(1 - span(t, -0.3, 0.25), span(t, 26.9, 27.3)), Math.max(during(t, -0.2, 0.2, 7.95, 8.3), during(t, 11.6, 12, 26.9, 27.3)));
  while (waits.length) await Promise.all(waits.splice(0));
  // The faster the camera goes, the more moments a frame is made of.
  const [x, y, z] = camera.position; set(t + 1 / FPS);
  const speed = Math.hypot(camera.position.x - x, camera.position.y - y, camera.position.z - z) * 100;
  expose(t, (at) => { hideAll(); set(at); }, quality > 1 ? Math.round(clamp(quality + speed / 16, quality, quality * 2)) : 1);
}

export const ready = (async () => {
  await Promise.all(["600 170px 'Romora Film'", "500 36px 'Romora Film'", "400 56px Android"].map((f) => document.fonts.load(f)));
  await Promise.all(["journey", "browse", "hand", "dual", "phone", "play-monitor", "play-handheld"].map(load));
  mon = monitor(); hand = handheld(); dual = clamshell(); tel = phone();
  for (const [id, d] of Object.entries({ mon, hand, dual, tel })) { d.id = id; scene.add(d.root); }
  plan();
  const cards = takes.journey.marks.cards[0].value.slice(0, 24);
  const cover = async (c, order) => textured(c.src.startsWith("http") && !c.src.startsWith(location.origin) ? `/picture?${encodeURIComponent(c.src)}` : c.src, order);
  covers.push(...(await Promise.all(cards.map((c) => cover(c, 6)))));
  for (const [i, c] of cards.entries()) { c.dim = i > 18; // Not downloaded yet: last in the grid, and drawn darker.
    const hole = patch(5); hole.material.uniforms.color.value.set(14 / 255, 16 / 255, 21 / 255); holes.push(hole); rings.push(patch(8)); }
  items.game = await cover(cards.find((c) => c.name.includes("Wind Waker HD")), 7);
  items.port = await textured(`/picture?${encodeURIComponent("https://recompstore.com/media/pc-zeldawwhdrecomp-cover-50fd118a.jpg")}`, 7);
  items.save = saveTile(); trail.push(...Array.from({ length: 14 }, () => patch(5)));
  const lit = async (name) => { const i = image(game(name, 24)); await i.ready; return colours(i); }, big = await lit("play-monitor"), small = await lit("play-handheld");
  LIGHT = [[0, DG.map((v) => v * 0.8)], [0.2, 1.6, GD], [1.8, 3.8, DG], [5.3, 6.3, GD], [7.9, 8.9, DG], [11.2, 11.7, GD.map((v) => v * 0.45)], [AT.play, AT.play + 0.4, big], [AT.closed, 14.8, DG], [15.4, 16.2, GD], [AT.handPlay, AT.handPlay + 0.4, small], [18.7, 19.6, DG], [21.4, 22.6, GD], [23.2, 24.2, DG], [26.3, 27.3, GD.map((v) => v * 0.3)], [AT.logo - 0.05, AT.logo + 0.3, GD]];
  const svg = await (await fetch("/brand/wordmark-dark-bg.svg")).text(); $("logo").innerHTML = svg.slice(svg.indexOf("<svg")); lettering($("logo").firstElementChild);
})();
Object.assign(window, { seek, filmReady: ready, LENGTH });
