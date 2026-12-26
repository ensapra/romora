// The film, as one function of time: `seek(t)` puts every device, caption and the green square
// where they are at `t` seconds. render.mjs walks it at 60 frames a second.
import { clamshell, handheld, monitor, phone, setRing } from "./devices.js";
import { background, camera, distance, expose, paint, scene, shoot, THREE, veil } from "./stage.js";

export const LENGTH = 25;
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
let mon, hand, dual, tel, logo;
const AT = { mon: [0, 0, 0], hand: [13, -1.8, 5], dual: [33, 0, 0], tel: [46, 0, 0] };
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

// ── The green square ──────────────────────────────────────────────────────────────────────────
/** A rounded rectangle lying in the world: filled, or (`ring` 1) only its outline. */
function patch(color, order) {
  const m = new THREE.Mesh(new THREE.PlaneGeometry(1, 1), new THREE.ShaderMaterial({
    transparent: true, depthTest: false, depthWrite: false, toneMapped: false,
    uniforms: { color: { value: V(color) }, size: { value: new THREE.Vector2(1, 1) }, r: { value: 0.1 }, ring: { value: 0 }, stroke: { value: 0.04 }, alpha: { value: 1 } },
    vertexShader: "varying vec2 p; uniform vec2 size; void main(){ p = position.xy * (size + .2); gl_Position = projectionMatrix * modelViewMatrix * vec4(p, 0., 1.); }",
    fragmentShader: `varying vec2 p; uniform vec3 color; uniform vec2 size; uniform float r, ring, stroke, alpha;
      void main(){ vec2 q = abs(p) - size * .5 + r; float d = length(max(q, 0.)) + min(max(q.x, q.y), 0.) - r, w = fwidth(d);
        float body = 1. - smoothstep(-w * .5, w * .5, d), hole = 1. - smoothstep(-w * .5, w * .5, d + stroke);
        gl_FragColor = vec4(color, alpha * body * (1. - ring * hole)); }`,
  }));
  m.renderOrder = order; m.frustumCulled = false; m.visible = false; scene.add(m);
  return m;
}
const flat = patch([61 / 255, 220 / 255, 132 / 255], 9), finger = patch([0.93, 0.93, 0.95], 5);
function lay(m, { p, q, w, h, r, ring = 0, opacity = 1 }) {
  m.visible = opacity > 0.001;
  m.position.copy(p); m.quaternion.copy(q);
  const u = m.material.uniforms; u.size.value.set(w, h); u.r.value = r; u.ring.value = ring; u.alpha.value = opacity;
}
const between = (a, b, k) => ({ p: a.p.clone().lerp(b.p, k), q: a.q.clone().slerp(b.q, k), w: mix(a.w, b.w, k), h: mix(a.h, b.h, k), r: mix(a.r, b.r, k), ring: mix(a.ring ?? 0, b.ring ?? 0, k) });
/** A box of the frame, as a place in the world right in front of the camera. */
const onFrame = (b) => ({ p: new THREE.Vector3(camera.position.x + (b.x + b.w / 2 - 960) / 100, camera.position.y - (b.y + b.h / 2 - 540) / 100, camera.position.z - distance(1)), q: new THREE.Quaternion(), w: b.w / 100, h: b.h / 100, r: b.r / 100, ring: 0 });
/** Romora's focus highlight around a box of the interface. */
function onScreen(screen, box) {
  const u = screen.unit * screen.group.getWorldScale(new THREE.Vector3()).x, g = 5;
  return { p: screen.point(box.x + box.w / 2, box.y + box.h / 2, 0.03), q: screen.group.getWorldQuaternion(new THREE.Quaternion()), w: (box.w + 2 * g) * u, h: (box.h + 2 * g) * u, r: 21 * u, ring: 1 };
}
/** The square as a thing you could hold. */
const cube = (() => {
  const s = new THREE.Shape(), w = 0.5, r = 0.25, e = 0.07, a = w - r;
  s.absarc(a, a, r, 0, Math.PI / 2); s.absarc(-a, a, r, Math.PI / 2, Math.PI); s.absarc(-a, -a, r, Math.PI, Math.PI * 1.5); s.absarc(a, -a, r, Math.PI * 1.5, Math.PI * 2);
  const g = new THREE.ExtrudeGeometry(s, { depth: 0.12, bevelEnabled: true, bevelSize: e, bevelOffset: -e, bevelThickness: e, bevelSegments: 10, curveSegments: 32 }).center();
  const m = new THREE.Mesh(g, new THREE.MeshPhysicalMaterial({ color: 0x3ddc84, roughness: 0.32, clearcoat: 0.6, clearcoatRoughness: 0.2, emissive: 0x3ddc84, emissiveIntensity: 0.22 }));
  m.castShadow = true; m.visible = false; scene.add(m);
  return m;
})();

const BELOW = { x: 960, y: 876, align: "center" };
const LEFT = { x: 170, y: 446, align: "left" };
function caption(t, list) {
  let shown = null, k = 0;
  for (const c of list) { const v = during(t, c.in, c.in + 0.35, c.out - 0.22, c.out); if (v > k) { k = v; shown = c; } }
  const box = $("captions");
  box.style.opacity = k;
  if (!shown) return;
  $("caption").textContent = shown.text;
  $("small").textContent = shown.small ?? "";
  const rise = (1 - span(t, shown.in, shown.in + 0.6, out)) * 16;
  Object.assign(box.style, { left: `${shown.at.x}px`, top: `${shown.at.y + rise}px`, textAlign: shown.at.align, transform: shown.at.align === "center" ? "translateX(-50%)" : "none" });
}

// The wordmark, from docs/brand/wordmark-dark-bg.svg: the logo's r is its first letter.
const LOGO = { w: 960 };
let home; // the square's place in the lockup
function lockup({ mark = 0, word = 0, opacity = 1 }) {
  Object.assign($("logo").style, { left: `${LOGO.x}px`, top: `${LOGO.y}px`, width: `${LOGO.w}px`, height: `${LOGO.h}px`, opacity, visibility: opacity * Math.max(mark, word) > 0 ? "visible" : "hidden" });
  logo.mark.style.clipPath = `inset(-5% -20% ${(1 - mark) * 105}% -20%)`;
  logo.mark.style.opacity = clamp(mark * 3);
  logo.word.style.opacity = word;
  logo.word.style.translate = `${(1 - word) * -10}px 0`;
}

// ── Scenes ────────────────────────────────────────────────────────────────────────────────────
const S = { logo: 0, store: 2.3, setup: 6.1, save: 10.6, hand: 13.3, dual: 17.8, phone: 20.8, all: 22.3 };
const CAPTIONS = [
  { in: 2.95, out: 5.95, text: "Games. Ports. Emulators.", small: "Bring your own games", at: BELOW },
  { in: 6.25, out: 8.05, text: "Pick a game.", at: BELOW },
  { in: 8.75, out: 10.6, text: "Press Play.", at: BELOW },
  { in: 11, out: 13.2, text: "Your save follows you.", at: BELOW },
  { in: 13.7, out: 16.1, text: "Made for controllers.", at: BELOW },
  { in: 18.35, out: 20.75, text: "Two screens.\nOne library.", at: LEFT },
  { in: 21, out: 22, text: "At home\non Android.", at: LEFT },
];
/** When the takes of the handheld, the two screens and the phone start, and from which frame. */
const PLAY = { hand: [S.hand + 0.15, 0], dual: [S.dual + 0.55, 28], phone: [S.phone + 0.35, 0] };
const frameOf = (name, t) => PLAY[name][1] + Math.max(0, t - PLAY[name][0]) * FPS;
const timeOf = (name, frame) => PLAY[name][0] + (frame - PLAY[name][1]) / FPS;
const pressedA = () => timeOf("hand", takes.hand.events.find((e) => e.button === "A" && e.down).frame);
const HERO = "/art/windwaker.jpg";

/** Film time to setup frames: the three steps are shown in `STEPS` seconds, however long they took. */
const STEPS = 1;
function setupFrame(t) {
  const m = takes.setup.marks, a = m.started.frame, b = m.ready.frame, x = (t - S.setup) * FPS;
  if (x < a) return x;
  if (x < a + STEPS * FPS) return a + ((x - a) / (STEPS * FPS)) * (b - a);
  return b + (x - a - STEPS * FPS);
}
const setupTime = (name) => { const m = takes.setup.marks, a = m.started.frame, b = m.ready.frame, f = m[name].frame; return S.setup + (f <= a ? f : f <= b ? a + ((f - a) / (b - a)) * STEPS * FPS : a + STEPS * FPS + (f - b)) / FPS; };
/** The moment Play is pressed: the mark is set 5 frames later, when A is let go and the page has closed. */
const playedAt = () => setupTime("played") - 6 / FPS;
const LINE = { x: 760, y: 1000, w: 400, h: 8 };
function progressLine(t, began, ready) {
  const m = takes.setup.marks, k = during(t, began, began + 0.2, ready + 0.1, ready + 0.35);
  const f = setupFrame(t);
  let p = clamp((f - m.started.frame) / (m.ready.frame - m.started.frame));
  if (m.progress) { let seen = 0; for (const e of m.progress) if (e.frame <= f) seen = Math.max(seen, e.value); p = f >= m.ready.frame ? 1 : Math.max(0.02, seen); }
  progressLine.p = mix(progressLine.p ?? p, p, 1);
  Object.assign($("line").style, { left: `${LINE.x}px`, top: `${LINE.y}px`, width: `${LINE.w}px`, opacity: k });
  $("line").firstElementChild.style.width = `${p * 100}%`;
}


// The two lamps, in Romora's green and a deeper one; they change sides from shot to shot.
const LIGHT = (() => {
  const G = [0.24, 0.86, 0.52], D = [0.03, 0.46, 0.33], a = [...G, ...D], b = [...D, ...G];
  return [
    [0, a.map((v) => v * 0.25)], [0.2, 1.6, a],
    [S.setup - 0.3, S.setup + 0.7, b], [8.6, 9.6, a], [S.save, S.save + 1, b],
    [S.hand - 0.2, S.hand + 0.8, a], [15.9, 16.9, b], [S.dual - 0.2, S.dual + 0.8, a],
    [S.phone - 0.2, S.phone + 0.7, b], [S.all, S.all + 0.9, a],
  ];
})();
/** The middle of the last picture, where all four stand together. */
const GROUP = [33.8, 0.8, -1];
const inGroup = (x, y, z) => [GROUP[0] + x, GROUP[1] + y, GROUP[2] + z];

function set(t) {
  const played = playedAt(), a = pressedA(), together = t >= S.all - 0.45;
  if (t >= 1.85 && t < S.hand + 0.9) {
    const up = span(t, 1.85, 2.9, out);
    stand(mon, t, [0, mix(-13, 0, up), mix(-7, 0, up)], along(t, [[0, [0.5, -0.6, 0]], [1.75, 3.1, [0.03, 0.34, 0]], [3.4, 6, [0.02, 0.16, 0]], [S.setup - 0.25, S.setup + 0.6, [0.02, 0.3, 0]], [7.2, 8.1, [0.02, -0.12, 0]], [played - 0.35, played + 0.7, [0.02, -0.3, 0]], [S.save, S.save + 0.9, [0.02, 0.42, 0]]]));
  }
  if (t >= S.save - 0.1 && t < S.dual + 0.7) {
    const leave = span(t, S.dual - 0.2, S.dual + 0.6);
    stand(hand, t, [AT.hand[0], AT.hand[1] + leave * 13, AT.hand[2] - leave * 3], along(t, [[0, [-0.16, -0.1, 0.1]], [S.save, S.save + 1.2, [-0.12, -0.34, 0.05]], [S.hand - 0.35, S.hand + 0.6, [-0.3, 0.42, -0.05]], [S.hand + 0.6, 15.9, [-0.26, 0.24, -0.03]], [15.75, 16.75, [-0.36, -0.5, 0.3]], [a + 0.2, a + 0.95, [-0.12, 0, 0]], [S.dual - 0.2, S.dual + 0.6, [-0.7, -0.5, 0.1]]]), along(t, [[0, 0.78], [S.hand - 0.35, S.hand + 0.6, 1]]));
  }
  if (t >= S.dual - 0.35 && t < S.phone + 0.6) {
    const up = span(t, S.dual - 0.3, S.dual + 0.35, out), leave = span(t, S.phone - 0.3, S.phone + 0.5);
    stand(dual, t, [AT.dual[0], mix(-13, 0, up) - leave * 14, 0], along(t, [[0, [-0.9, 0.5, 0]], [S.dual - 0.25, S.dual + 0.9, [-0.2, -0.4, 0.03]], [S.dual + 0.9, S.phone, [-0.16, -0.2, 0.01]], [S.phone - 0.3, S.phone + 0.5, [0.4, 0.3, 0]]]));
    dual.hinge(0.955 * span(t, S.dual - 0.1, S.dual + 0.75));
  }
  if (t >= S.phone - 0.3) {
    const up = span(t, S.phone - 0.25, S.phone + 0.65, out);
    stand(tel, t, [AT.tel[0], mix(-13, 0, up), 0], along(t, [[0, [-0.5, 0.7, 0.1]], [S.phone - 0.25, S.phone + 0.8, [-0.12, -0.5, 0.06]], [S.all - 0.25, S.all + 0.7, [-0.05, -0.42, 0]]]));
  }
  if (together) {
    const inn = (d) => 1 - span(t, S.all - 0.4 + d, S.all + 0.55 + d, out), slow = 0.08 * clamp((t - S.all) / 1.6);
    const at = (p, down) => { const [x, y, z] = inGroup(...p); return [x, y - down, z]; };
    stand(mon, t, at([-6.9, 2.6, -4], 17 * inn(0)), [0.02, 0.36 - slow, 0]);
    stand(hand, t, at([-6.6, -5.2, 2], 14 * inn(0.08)), [-0.42, 0.32 - slow, 0], 0.7);
    stand(dual, t, at([4.9, -0.4, 0], 18 * inn(0.14)), [-0.14, -0.12 - slow, 0], 0.92);
    dual.hinge(0.955);
  }

  const cam = travel(t, [
    on(mon, 640, 380, 0.98, 960, 420),
    [2.3, 3.5, on(mon, 560, 470, 1.3, 960, 410)],
    [3.5, 6, on(mon, 700, 470, 1.36, 960, 410)],
    [S.setup - 0.25, S.setup + 0.6, on(mon, 560, 300, 1.42, 960, 440)],
    [6.95, 7.9, on(mon, 690, 260, 1.24, 960, 410)],
    [played - 0.3, played + 0.7, on(mon, 640, 360, 0.98, 960, 425)],
    [S.save - 0.1, S.save + 0.95, () => seen(V([6.6, -1.2, 3]), 0.62, 960, 450)],
    [S.hand - 0.4, S.hand + 0.6, on(hand, 480, 250, 0.94, 960, 450)],
    [S.hand + 0.6, 15.9, on(hand, 480, 250, 1, 960, 450)],
    [15.75, 16.75, on(hand, 1010, 190, 2.4, 1130, 540)],
    [a + 0.2, a + 0.95, on(hand, 480, 270, 1.06, 960, 540)],
    [S.dual - 0.25, S.dual + 0.8, () => seen(V([AT.dual[0], -0.1, 0]), 0.76, 1310, 545)],
    [S.phone - 0.3, S.phone + 0.65, () => seen(V(AT.tel), 1, 1330, 545)],
    [S.all - 0.35, S.all + 0.65, () => seen(V(inGroup(1.1, -0.9, 0)), 0.55, 960, 540)],
    [S.all + 0.5, S.all + 2.2, () => seen(V(inGroup(1.1, -0.9, 0)), 0.52, 960, 540)],
  ]);
  shoot(...cam);
  // One light for all the moments of a frame: the reflections are slow to make.
  const w = along(Math.floor(t * FPS + 0.01) / FPS, LIGHT);
  background.t.value = t;
  paint(w.slice(0, 3), w.slice(3));
  // The rings under the sticks glow in the same light.
  const top = Math.max(...w.slice(0, 3)); setRing(...w.slice(0, 3).map((v) => 0.2 + 0.8 * (v / top) ** 1.6));
  // The light far behind moves less than the devices do.
  background.shift.value.set((cam[0] - 4) * 0.012, cam[1] * 0.02);
}

/** What is on every screen, and which buttons are down. */
function screens(t) {
  const m = mon.screen.uniforms, together = t >= S.all - 0.45;
  m.k.value = 0; m.zoomB.value = 1; m.lit.value = 1;
  if (t < S.setup + 0.2) {
    show(mon.screen, "a", srcOf("store", (t - S.store) * FPS));
    if (t > S.setup - 0.3) { show(mon.screen, "b", srcOf("setup", 0)); m.k.value = span(t, S.setup - 0.05, S.setup + 0.05); }
  } else if (!together) {
    const played = playedAt();
    show(mon.screen, "a", srcOf("setup", setupFrame(Math.min(t, played))));
    if (t > S.setup + 0.6) { show(mon.screen, "b", HERO); m.k.value = span(t, played + 0.03, played + 0.4); m.zoomB.value = mix(1.12, 1.02, span(t, played, played + 2, out)); }
  } else show(mon.screen, "a", srcOf("store", takes.store.marks.dusklight.frame));

  const h = together ? takes.hand.marks.first.frame : frameOf("hand", t), a = pressedA(), u = hand.screen.uniforms;
  show(hand.screen, "a", srcOf("hand", h));
  u.lit.value = span(t, LANDS - 0.05, LANDS + 0.35); u.k.value = 0;
  if (!together && t > S.hand) { show(hand.screen, "b", HERO); u.k.value = span(t, a + 0.12, a + 0.5); u.zoomB.value = mix(1.12, 1.02, span(t, a, a + 1.6, out)); }
  hand.light(!together && t > S.hand ? buttons("hand", h) : {});

  const d = together ? last(takes.dual) : frameOf("dual", t), art = artAt(d), wake = span(t, S.dual + 0.25, S.dual + 0.7);
  show(dual.screens.main, "a", srcOf("dual", d));
  dual.light(together ? {} : buttons("dual", d));
  // A new game: its name at once, and its art in over 280 ms, as SecondScreen.kt does.
  if (art.now) { upper("a", art.now, false); upper("b", art.now, true); dual.screens.art.uniforms.k.value = art.k; }
  dual.screens.main.uniforms.lit.value = dual.screens.art.uniforms.lit.value = wake;

  const f = frameOf("phone", t);
  show(tel.screen, "a", srcOf("phone", f));
  tel.screen.uniforms.lit.value = 1;
  const near = (takes.phone.marks.finger ?? []).reduce((b, p) => (Math.abs(p.frame - f) < Math.abs((b?.frame ?? 1e9) - f) ? p : b), null);
  const touch = near ? clamp(1 - Math.abs(near.frame - f) / 9) : 0;
  finger.visible = false;
  if (touch > 0 && t > S.phone) lay(finger, { p: tel.screen.point(near.x, near.y, 0.03), q: tel.screen.group.getWorldQuaternion(new THREE.Quaternion()), w: 0.6, h: 0.6, r: 0.3, opacity: touch * 0.4 });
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

/** When the save reaches the handheld. */
const LANDS = S.save + 1.75;
/** The green square's way through the film. */
function square(t) {
  flat.visible = cube.visible = false;
  if (t < 1.85) {
    // It turns out of the dark, faces you, and takes its place in the logo.
    const big = onFrame({ x: 960 - 70, y: 540 - 70, w: 140, h: 140, r: 35 }), turn = span(t, 0, 0.75, out), go = span(t, 0.6, 1.1, swift), faced = span(t, 0.55, 0.65);
    if (faced < 1) { cube.visible = true; cube.position.copy(big.p); cube.scale.setScalar(1.4 * mix(0.2, 1, span(t, 0, 0.55, out))); cube.rotation.set((1 - turn) * 1.5, (1 - turn) * -3.6, (1 - turn) * 0.5); }
    lay(flat, { ...between(big, onFrame(home), go), opacity: faced });
    lockup({ mark: span(t, 0.8, 1.2), word: span(t, 0.95, 1.35), opacity: 1 - span(t, 1.68, 1.85) });
  } else if (t < 3.2) {
    // The logo's square becomes the focus highlight on the first port.
    const k = span(t, 1.85, 2.7, swift);
    lockup({ mark: 1, word: 1, opacity: 1 - span(t, 1.68, 1.85) });
    lay(flat, { ...between(onFrame(home), onScreen(mon.screen, takes.store.marks.dusklight.box), k), ring: span(t, 1.95, 2.35), opacity: 1 - span(t, 2.75, 3) });
  } else if (t > S.save + 0.3 && t < LANDS + 0.3) {
    // The save: out of the monitor, over to the handheld.
    const go = span(t, S.save + 0.7, LANDS), born = span(t, S.save + 0.3, S.save + 0.75, out), sink = span(t, LANDS - 0.05, LANDS + 0.2);
    cube.visible = sink < 1;
    cube.position.copy(mon.screen.point(640, 360, 0.2 + born * 1.2).lerp(hand.screen.point(480, 270, 0.1), go));
    cube.position.y += Math.sin(go * Math.PI) * 2.6; cube.position.z += Math.sin(go * Math.PI) * 2;
    cube.rotation.set(Math.sin(go * Math.PI) * 0.7, mix(0.3, -0.4, go) + go * Math.PI * 2, 0);
    cube.scale.setScalar(1.25 * born * (1 - sink));
  } else if (t > S.all + 0.6) {
    // Everything goes but the square, which is the logo's again.
    const go = span(t, S.all + 1.1, S.all + 1.7, swift);
    lay(flat, { ...between(onScreen(mon.screen, takes.store.marks.dusklight.box), onFrame(home), go), ring: 1 - span(t, S.all + 1.15, S.all + 1.5), opacity: span(t, S.all + 0.7, S.all + 1) });
    lockup({ mark: span(t, S.all + 1.45, S.all + 1.85), word: span(t, S.all + 1.6, S.all + 2) });
  }
}

/** One composed picture, for trying a look: poses by device, a camera, two lights and a caption. */
export async function frame({ t = 3, poses, shot, light, put = [], hinge = 0.955, down = {}, words, at = "below", samples = 10, clear = 0, art, block, logo }) {
  waits.length = 0; lockup({ opacity: 0 }); $("line").style.opacity = 0; flat.visible = cube.visible = finger.visible = false;
  const devices = { mon, hand, dual, tel };
  for (const [dev, name, layer, src] of put) { const s = devices[dev].screens[name]; show(s, layer, Array.isArray(src) ? srcOf(...src) : src); s.uniforms.lit.value = 1; s.uniforms.k.value = layer === "b" ? 1 : 0; }
  if (art !== undefined) { upper("a", artAt(art).now, true); dual.screens.art.uniforms.lit.value = 1; dual.screens.art.uniforms.k.value = 0; }
  dual.hinge(hinge);
  for (const [id, d] of Object.entries(devices)) d.light(down[id] ?? {});
  const top = (c) => c.map((v) => 0.2 + 0.8 * (v / Math.max(...c)) ** 1.6);
  setRing(...top(light[0]));
  const pose = () => {
    for (const d of Object.values(devices)) d.root.visible = false;
    for (const [id, p, r, s] of poses) stand(devices[id], t, p, r, s);
    const [dev, x, y, s, atX, atY] = shot;
    shoot(...(dev ? on(devices[dev], x, y, s, atX, atY)() : seen(V(x), s, atX, atY)));
    background.t.value = t; background.shift.value.set(0, 0); paint(...light);
    if (block) { cube.visible = true; cube.position.set(...block[0]); cube.rotation.set(...block[1]); cube.scale.setScalar(block[2]); }
    if (logo) lay(flat, onFrame(home));
  };
  if (logo) lockup({ mark: 1, word: 1 });
  pose(); veil(0, clear);
  caption(1, words ? [{ in: 0, out: 9, ...words, at: { below: BELOW, left: LEFT }[at] }] : []);
  $("captions").style.opacity = words ? 1 : 0;
  while (waits.length) await Promise.all(waits.splice(0));
  expose(t, pose, samples);
}

export async function seek(t) {
  waits.length = 0;
  for (const d of [mon, hand, dual, tel]) d.root.visible = false;
  lockup({ opacity: 0 });
  $("line").style.opacity = 0;
  set(t); screens(t); square(t);
  if (t > S.setup && t < S.save) progressLine(t, setupTime("started"), setupTime("ready"));
  veil(span(t, S.all + 1.05, S.all + 1.5), during(t, 2.6, 3, S.save - 0.1, S.save + 0.3));
  caption(t, CAPTIONS);
  while (waits.length) await Promise.all(waits.splice(0));
  // The faster the camera goes, the more moments a frame is made of.
  const [x, y, z] = camera.position; set(t + 1 / FPS);
  const speed = Math.hypot(camera.position.x - x, camera.position.y - y, camera.position.z - z) * 100;
  expose(t, (at) => { for (const d of [mon, hand, dual, tel]) d.root.visible = false; set(at); square(at); }, quality > 1 ? Math.round(clamp(quality + speed / 16, quality, quality * 2)) : 1);
}

/** When the sounds happen (sound.mjs), taken from the recordings so they follow what is seen. */
export function cues() {
  return [
    { at: setupTime("picked"), kind: "open" }, { at: playedAt(), kind: "play" },
    { at: LANDS, kind: "land" }, { at: pressedA(), kind: "play" }, { at: S.all + 1.65, kind: "logo" },
  ];
}

export const ready = (async () => {
  await Promise.all(["600 170px 'Romora Film'", "400 56px Android"].map((f) => document.fonts.load(f)));
  mon = monitor(); hand = handheld(); dual = clamshell(); tel = phone();
  for (const [id, d] of Object.entries({ mon, hand, dual, tel })) { d.id = id; scene.add(d.root); }
  const svg = await (await fetch("/brand/wordmark-dark-bg.svg")).text();
  $("logo").innerHTML = svg.slice(svg.indexOf("<svg"));
  const [mark, word] = $("logo").querySelectorAll("svg > g");
  // The official square, drawn by the travelling one while the film runs.
  const rect = mark.querySelector("rect"), { width, height } = $("logo").querySelector("svg").viewBox.baseVal;
  LOGO.h = (LOGO.w * height) / width; LOGO.x = (1920 - LOGO.w) / 2; LOGO.y = (1080 - LOGO.h) / 2;
  Object.assign($("logo").style, { left: `${LOGO.x}px`, top: `${LOGO.y}px`, width: `${LOGO.w}px`, height: `${LOGO.h}px` });
  const b = rect.getBoundingClientRect();
  home = { x: b.x, y: b.y, w: b.width, h: b.height, r: b.width / 4 };
  rect.style.visibility = "hidden";
  logo = { mark, word };
  await Promise.all(["store", "setup", "hand", "dual", "phone"].map(load));
  await Promise.all(["600 64px 'Romora Film'", "500 36px 'Romora Film'"].map((f) => document.fonts.load(f)));
})();
Object.assign(window, { frame, seek, cues, filmReady: ready, LENGTH });
