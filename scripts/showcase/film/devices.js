// Plain, unbranded devices, modelled around the recorded screens. Measures are in units of 100 CSS
// pixels of the screen, so a device's screen is as wide as its recording.
import { THREE } from "./stage.js";

// ── Materials ─────────────────────────────────────────────────────────────────────────────────
const mat = (color, roughness, metalness, more = {}) => new THREE.MeshPhysicalMaterial({ color, roughness, metalness, ...more });
/** A fine height map: `dots` for a textured grip, otherwise the grain of moulded plastic. */
function grain(size, repeat, dots) {
  const c = document.createElement("canvas"); c.width = c.height = size;
  const g = c.getContext("2d");
  if (dots) {
    g.fillStyle = "#000"; g.fillRect(0, 0, size, size);
    const n = 4, d = size / n;
    for (let y = -1; y <= n; y++) for (let x = -1; x <= n; x++) { const cx = (x + (y & 1 ? 0.75 : 0.25)) * d, cy = (y + 0.5) * d, q = g.createRadialGradient(cx, cy, 0, cx, cy, d * 0.5); q.addColorStop(0, "#fff"); q.addColorStop(0.6, "#999"); q.addColorStop(1, "#0000"); g.fillStyle = q; g.fillRect(cx - d, cy - d, 2 * d, 2 * d); }
  } else { let seed = 7; const i = g.createImageData(size, size); for (let k = 0; k < i.data.length; k += 4) { seed = (seed * 16807) % 2147483647; i.data[k] = i.data[k + 1] = i.data[k + 2] = 110 + (seed % 60); i.data[k + 3] = 255; } g.putImageData(i, 0, 0); }
  const t = new THREE.CanvasTexture(c); t.wrapS = t.wrapT = THREE.RepeatWrapping; t.repeat.set(repeat, repeat); t.anisotropy = 8;
  return t;
}
const fine = grain(256, 0.9), grip = grain(128, 5, true);
// Two finishes: a light one with dark controls, and a dark one.
const finish = (shell, plate, disc) => ({
  shell: mat(shell, 0.52, 0, { bumpMap: fine, bumpScale: 0.35, clearcoat: 0.15, clearcoatRoughness: 0.5 }),
  plate: mat(plate, 0.3, 0, { clearcoat: 1, clearcoatRoughness: 0.05 }),
  disc: mat(disc, 0.34, 0.85),
});
const PEARL = finish(0x7f838c, 0x8d919a, 0x6f747f), ONYX = finish(0x1b1c20, 0x08090b, 0x2c2e34);
const M = {
  metal: mat(0x565a63, 0.36, 0.95),
  dark: mat(0x0c0d10, 0.55, 0),
  rubber: mat(0x15161a, 0.72, 0),
  glass: mat(0x030406, 0.12, 0, { clearcoat: 1, clearcoatRoughness: 0.04 }),
  key: () => mat(0x17181d, 0.36, 0, { clearcoat: 0.7, clearcoatRoughness: 0.25, emissive: 0x3ddc84, emissiveIntensity: 0 }),
};
/** The light rings under the sticks: they take the colour of the game on show. */
const ring = new THREE.ShaderMaterial({ toneMapped: false, uniforms: { color: { value: new THREE.Vector3(1, 1, 1) } },
  vertexShader: "varying vec2 v; void main(){ v = (uv - .5) * 2.; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }",
  // Brightest along its middle, like light through frosted plastic.
  fragmentShader: "varying vec2 v; uniform vec3 color; void main(){ float d = (length(v) - .86) / .13; float k = exp(-d * d * 1.6); gl_FragColor = vec4(color * mix(.16, .92, k) + k * k * .1, 1.); }" });
export const setRing = (r, g, b) => ring.uniforms.color.value.set(r, g, b);

// ── Shapes ────────────────────────────────────────────────────────────────────────────────────
function rounded(w, h, r, path = new THREE.Shape()) {
  const x = -w / 2, y = -h / 2;
  path.moveTo(x + r, y); path.lineTo(x + w - r, y); path.absarc(x + w - r, y + r, r, -Math.PI / 2, 0);
  path.lineTo(x + w, y + h - r); path.absarc(x + w - r, y + h - r, r, 0, Math.PI / 2);
  path.lineTo(x + r, y + h); path.absarc(x + r, y + h - r, r, Math.PI / 2, Math.PI);
  path.lineTo(x, y + r); path.absarc(x + r, y + r, r, Math.PI, Math.PI * 1.5);
  return path;
}
/** Cuts round wells into a shape: [x, y, radius]. */
const cut = (shape, wells) => { for (const [x, y, r] of wells) shape.holes.push(new THREE.Path().absarc(x, y, r, 0, Math.PI * 2, true)); return shape; };
/** A slab with soft edges: `w` x `h` outside, its front face at z 0. */
function slab(shape, d, bevel) {
  const g = new THREE.ExtrudeGeometry(shape, { depth: Math.max(0.001, d - 2 * bevel), bevelEnabled: true, bevelSize: bevel, bevelOffset: -bevel, bevelThickness: bevel, bevelSegments: 10, curveSegments: 40 });
  g.translate(0, 0, -(d - bevel));
  return g;
}
const mesh = (g, m, x = 0, y = 0, z = 0) => { const o = new THREE.Mesh(g, m); o.position.set(x, y, z); o.castShadow = o.receiveShadow = true; return o; };
const turned = (points, m) => { const o = mesh(new THREE.LatheGeometry(points.map(([x, y]) => new THREE.Vector2(x, y)), 72), m); o.rotation.x = Math.PI / 2; return o; };

function label(text, size, color = "#aeb5c4", weight = 600) {
  const c = document.createElement("canvas"); c.width = c.height = 256;
  const g = c.getContext("2d");
  g.font = `${weight} ${text.length > 1 ? 132 : 170}px "Romora Film", sans-serif`; g.textAlign = "center"; g.textBaseline = "middle"; g.fillStyle = color;
  g.fillText(text, 128, 138);
  return plane(c, size);
}
function arrow(size, turn) {
  const c = document.createElement("canvas"); c.width = c.height = 128;
  const g = c.getContext("2d"); g.fillStyle = "#aeb5c4"; g.translate(64, 64); g.rotate(turn);
  g.beginPath(); g.moveTo(0, -30); g.lineTo(30, 22); g.lineTo(-30, 22); g.closePath(); g.fill();
  return plane(c, size);
}
function plane(canvas, size) {
  const map = new THREE.CanvasTexture(canvas); map.colorSpace = THREE.SRGBColorSpace; map.anisotropy = 8;
  const o = new THREE.Mesh(new THREE.PlaneGeometry(size, size), new THREE.MeshBasicMaterial({ map, transparent: true, toneMapped: false, depthWrite: false }));
  o.renderOrder = 3;
  return o;
}

// ── Screens ───────────────────────────────────────────────────────────────────────────────────
/** A lit screen of w x h: `show(image)` puts a picture on it, `fade(image, k)` one over it. */
function screen(w, h, r, px, py) {
  const g = new THREE.ShapeGeometry(rounded(w, h, r), 24), p = g.attributes.position, uv = g.attributes.uv;
  for (let i = 0; i < p.count; i++) uv.setXY(i, p.getX(i) / w + 0.5, p.getY(i) / h + 0.5);
  const blank = new THREE.DataTexture(new Uint8Array([0, 0, 0, 255]), 1, 1); blank.needsUpdate = true;
  const material = new THREE.ShaderMaterial({
    toneMapped: false,
    uniforms: { a: { value: blank }, b: { value: blank }, k: { value: 0 }, lit: { value: 1 }, zoomB: { value: 1 }, fitA: { value: new THREE.Vector2(1, 1) }, fitB: { value: new THREE.Vector2(1, 1) } },
    vertexShader: "varying vec2 v; void main(){ v = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.); }",
    fragmentShader: "varying vec2 v; uniform sampler2D a, b; uniform float k, lit, zoomB; uniform vec2 fitA, fitB; void main(){ vec3 c = mix(texture2D(a, (v - .5) * fitA + .5, -.6).rgb, texture2D(b, (v - .5) * fitB / zoomB + .5, -.6).rgb, k); gl_FragColor = vec4(c * lit, 1.); }",
  });
  const lit = new THREE.Mesh(g, material);
  // The glass over it: only its reflections, faint enough to read through.
  const sheen = new THREE.Mesh(g, new THREE.MeshPhysicalMaterial({ color: 0x000000, roughness: 0.22, metalness: 0, opacity: 0.1, transparent: true, blending: THREE.AdditiveBlending, depthWrite: false }));
  sheen.position.z = 0.004; sheen.renderOrder = 2;
  const group = new THREE.Group(); group.add(lit, sheen);
  /** Where the interface's pixel (x, y) is in the world. */
  const point = (x, y, z = 0) => { group.updateWorldMatrix(true, false); return group.localToWorld(new THREE.Vector3((x / px - 0.5) * w, (0.5 - y / py) * h, z)); };
  return { group, unit: w / px, aspect: w / h, uniforms: material.uniforms, point };
}

// ── Controls ──────────────────────────────────────────────────────────────────────────────────
/** A control that sinks and lights up when pressed. */
function pressable(node, material, depth, marks = []) {
  const z = node.position.z;
  return (v) => { node.position.z = z - depth * v; material.emissiveIntensity = 0.85 * v; for (const m of marks) m.material.color.setScalar(1 - v * 0.92); };
}
function stick(parent, x, y, r, look) {
  const o = new THREE.Group(); o.position.set(x, y, 0);
  // A moulded lip, a lit ring down in the well, the stem, and a knurled cap with a textured dish.
  o.add(turned([[r * 0.9, 0.0], [r * 0.93, 0.035], [r * 1.0, 0.04], [r * 1.06, 0.015], [r * 1.08, -0.01]], look.plate));
  o.add(turned([[r * 0.93, 0.02], [r * 0.9, -0.1], [r * 0.86, -0.2], [r * 0.5, -0.24], [0, -0.24]], M.dark));
  const lit = new THREE.Mesh(new THREE.RingGeometry(r * 0.56, r * 0.83, 72), ring); lit.position.z = -0.17; o.add(lit);
  o.add(turned([[r * 0.46, -0.2], [r * 0.3, 0.3], [0, 0.3]], M.rubber));
  const s = new THREE.Shape(), teeth = 40, n = teeth * 8;
  for (let i = 0; i <= n; i++) { const a = (i / n) * Math.PI * 2, q = r * (0.665 + 0.017 * Math.cos(a * teeth)); i ? s.lineTo(Math.cos(a) * q, Math.sin(a) * q) : s.moveTo(q, 0); }
  const rim = mesh(new THREE.ExtrudeGeometry(s, { depth: 0.1, bevelEnabled: true, bevelSize: 0.05, bevelOffset: -0.05, bevelThickness: 0.05, bevelSegments: 5 }), M.rubber, 0, 0, 0.36); o.add(rim);
  const dish = turned([[0, 0.5], [r * 0.3, 0.51], [r * 0.5, 0.535], [r * 0.575, 0.555], [r * 0.615, 0.56], [r * 0.63, 0.52]], M.rubber); o.add(dish);
  const g = new THREE.CircleGeometry(r * 0.53, 48), top = mesh(g, mat(0x1b1c21, 0.6, 0, { bumpMap: grip, bumpScale: 5 }), 0, 0, 0.53);
  const p = g.attributes.position; for (let i = 0; i < p.count; i++) p.setZ(i, 0.03 * ((p.getX(i) ** 2 + p.getY(i) ** 2) / (r * 0.53) ** 2) - 0.022 + 0.01); g.computeVertexNormals();
  o.add(top); parent.add(o);
}
/** A round dish in the faceplate, with a bright turned edge. */
function dish(parent, x, y, r, look) {
  const o = new THREE.Group(); o.position.set(x, y, 0);
  o.add(turned([[r * 0.955, -0.02], [r * 0.97, 0.02], [r * 1.0, 0.026], [r * 1.025, 0.012], [r * 1.03, -0.01]], look.disc));
  o.add(turned([[r * 0.96, 0.004], [0, 0.004]], look === PEARL ? look.disc : M.dark));
  parent.add(o);
}
/** The speaker's slanted slots, and the small button beside it. */
function speaker(parent, x, y, side, look) {
  const o = new THREE.Group(); o.position.set(x, y, 0); parent.add(o);
  o.add(mesh(slab(rounded(1.5, 0.52, 0.26), 0.03, 0.012), look.plate, 0, 0, 0.012));
  for (let i = -2; i <= 2; i++) { const slot = new THREE.Mesh(new THREE.ShapeGeometry(rounded(0.09, 0.36, 0.045), 12), M.dark); slot.position.set(i * 0.19, 0, 0.014); slot.rotation.z = -0.5; o.add(slot); }
  o.add(turned([[0.2, 0], [0.2, 0.05], [0.17, 0.075], [0, 0.08]], look === PEARL ? look.plate : M.key()).translateX(side * 1.05));
}

function round(parent, press, id, x, y, r) {
  const m = M.key(), o = new THREE.Group(); o.position.set(x, y, 0);
  o.add(turned([[r, -0.05], [r, 0.1], [r * 0.95, 0.145], [r * 0.84, 0.16], [0, 0.17]], m));
  const text = label(id, r * 1.5); text.position.z = 0.176; o.add(text); parent.add(o);
  press[id] = pressable(o, m, 0.07, [text]);
}
function face(parent, press, x, y, d, r, look) { dish(parent, x, y, d + r * 1.28, look); round(parent, press, "Y", x, y + d, r); round(parent, press, "X", x - d, y, r); round(parent, press, "B", x + d, y, r); round(parent, press, "A", x, y - d, r); }
function dpad(parent, press, x, y, r, t, look) {
  dish(parent, x, y, r * 1.22, look);
  const o = new THREE.Group(); o.position.set(x, y, 0); parent.add(o);
  for (const [id, dx, dy, a] of [["UP", 0, 1, 0], ["RIGHT", 1, 0, -Math.PI / 2], ["DOWN", 0, -1, Math.PI], ["LEFT", -1, 0, Math.PI / 2]]) {
    // Each arm is a key of its own with a tapered inner end, so together they make one cross.
    const s = new THREE.Shape(), w = t / 2, e = r * 0.96, q = 0.09;
    s.moveTo(0, 0.015); s.lineTo(w - 0.01, w); s.lineTo(w - 0.01, e - q); s.absarc(w - 0.01 - q, e - q, q, 0, Math.PI / 2); s.lineTo(-w + 0.01 + q, e); s.absarc(-w + 0.01 + q, e - q, q, Math.PI / 2, Math.PI); s.lineTo(-w + 0.01, w); s.closePath();
    const m = M.key(), arm = new THREE.Group();
    const body = mesh(slab(s, 0.2, 0.03), m, 0, 0, 0.15); body.rotation.z = a; arm.add(body);
    const tick = arrow(t * 0.62, -a); tick.position.set(dx * r * 0.66, dy * r * 0.66, 0.156); arm.add(tick);
    o.add(arm); press[id] = pressable(arm, m, 0.06, [tick]);
  }
}
/** A shoulder button: a band that follows the shell round its corner. */
function shoulder(parent, press, id, side, w, h, r, inner, look) {
  // The shell's own outline, a little higher and tucked behind it, so it tapers away down the side.
  const s = new THREE.Shape(), cx = w / 2 - r - 0.03, cy = h / 2 - r, up = 0.36;
  s.moveTo(inner, cy); s.lineTo(inner, cy + r + up - 0.22); s.quadraticCurveTo(inner, cy + r + up, inner + 0.3, cy + r + up);
  s.lineTo(cx, cy + r + up); s.absarc(cx, cy + up, r, Math.PI / 2, 0, true); s.lineTo(cx + r, cy); s.closePath();
  const m = mat(look === PEARL ? 0x7d818a : 0x26282d, 0.4, 0, { clearcoat: 0.6, clearcoatRoughness: 0.3, emissive: 0x3ddc84, emissiveIntensity: 0 }), o = new THREE.Group();
  o.position.z = -0.2; if (side < 0) o.scale.x = -1;
  o.add(mesh(slab(s, 0.5, 0.07), m)); o.add(mesh(slab(s, 0.45, 0.12), look.shell, 0, -0.12, -0.54));
  const text = label(id, 0.34, look === PEARL ? "#3a3d45" : "#aeb5c4", 700); text.position.set((inner + cx) / 2 + 0.15, cy + r + up - 0.19, 0.006); if (side < 0) text.scale.x = -1; o.add(text); parent.add(o);
  press[id] = (v) => { o.position.y = -0.07 * v; m.emissiveIntensity = 0.9 * v; if (look !== PEARL) text.material.color.setScalar(1 - v * 0.92); };
}

/** The device: `root` to move it by, `screens` by name, `light(down)` for its buttons. */
const device = (root, screens, press = {}) => ({ root, screens, screen: Object.values(screens)[0], light: (down) => { for (const id in press) press[id](down[id] ?? 0); } });

// ── Devices ───────────────────────────────────────────────────────────────────────────────────
export function monitor() {
  const root = new THREE.Group(), W = 13.04, H = 7.44;
  root.add(mesh(slab(rounded(W, H, 0.2), 0.3, 0.05), M.metal, 0, 0, 0));
  root.add(mesh(slab(rounded(W - 0.07, H - 0.07, 0.17), 0.03, 0.008), M.glass, 0, 0, 0.012));
  root.add(mesh(slab(rounded(8, 4.4, 0.5), 0.35, 0.15), M.metal, 0, -0.2, -0.28));
  const main = screen(12.8, 7.2, 0.06, 1280, 720); main.group.position.z = 0.018; root.add(main.group);
  // One bent sheet of metal: neck and foot.
  const foot = mesh(slab(rounded(4.4, 2.6, 0.22), 0.12, 0.04), M.metal, 0, -5.02, 0.2); foot.rotation.x = -Math.PI / 2; root.add(foot);
  const neck = mesh(slab(rounded(1.7, 3.6, 0.1), 0.14, 0.04), M.metal, 0, -3.5, -0.72); neck.rotation.x = -0.1; root.add(neck);
  return device(root, { main });
}

// To the measures of a 6-inch Odin 3: 224.8 x 87.5 x 16.6 mm, 13.8 mm to a unit.
export function handheld() {
  const root = new THREE.Group(), press = {}, W = 16.25, H = 6.36, R = 2.3, look = ONYX;
  const wells = [[-6.72, 1.55, 0.8], [6.45, -0.8, 0.8]];
  root.add(mesh(slab(cut(rounded(W, H, R), wells), 0.95, 0.24), look.shell, 0, 0, -0.03));
  root.add(mesh(slab(rounded(W - 1.6, H - 0.7, R - 0.4), 0.5, 0.24), look.shell, 0, 0, -0.8));
  root.add(mesh(slab(cut(rounded(W - 0.26, H - 0.26, R - 0.13), wells), 0.09, 0.03), look.plate, 0, 0, 0.03));
  const at = new THREE.Group(); at.position.z = 0.03; root.add(at);
  at.add(mesh(new THREE.ShapeGeometry(rounded(9.76, 5.56, 0.09), 24), M.glass, 0, 0, 0.007));
  const main = screen(9.6, 5.4, 0.06, 960, 540); main.group.position.z = 0.012; at.add(main.group);
  stick(at, -6.72, 1.55, 0.88, look); dpad(at, press, -6.45, -0.72, 0.76, 0.5, look); speaker(at, -6.55, -2.25, 1, look);
  face(at, press, 6.6, 1.5, 0.62, 0.31, look); stick(at, 6.45, -0.8, 0.88, look); speaker(at, 6.55, -2.25, -1, look);
  for (const x of [-5.4, 5.4]) at.add(mesh(slab(rounded(0.36, 0.3, 0.08), 0.1, 0.03), look.plate, x, 2.62, 0.05));
  shoulder(root, press, "LB", -1, W, H, R, 4.7, look); shoulder(root, press, "RB", 1, W, H, R, 4.7, look);
  return device(root, { main }, press);
}

export function clamshell() {
  const root = new THREE.Group(), press = {}, W = 10.9, H = 6.0, R = 0.95, look = ONYX, half = new THREE.Group(), lid = new THREE.Group();
  root.add(half, lid);
  half.position.y = -H / 2 - 0.1;
  const wells = [[-4.12, -1.0, 0.73], [4.12, -1.0, 0.73]];
  half.add(mesh(slab(cut(rounded(W, H, R), wells), 0.85, 0.22), look.shell, 0, 0, -0.03));
  half.add(mesh(slab(cut(rounded(W - 0.2, H - 0.2, R - 0.1), wells), 0.08, 0.03), look.plate, 0, 0, 0.02));
  const at = new THREE.Group(); at.position.z = 0.02; half.add(at);
  at.add(mesh(new THREE.ShapeGeometry(rounded(5.6, 4.9, 0.1), 24), M.glass, 0, 0, 0.007));
  const main = screen(5.42, 4.72, 0.07, 620, 540); main.group.position.z = 0.012; at.add(main.group);
  dpad(at, press, -4.12, 1.12, 0.7, 0.46, look); stick(at, -4.12, -1.0, 0.8, look);
  face(at, press, 4.12, 1.12, 0.58, 0.29, look); stick(at, 4.12, -1.0, 0.8, look);
  // The lid turns on the hinge's axis, just above the lower half's face.
  lid.position.z = 0.04;
  const panel = new THREE.Group(); panel.position.y = H / 2 + 0.1; lid.add(panel);
  panel.add(mesh(slab(rounded(W, H, R), 0.42, 0.15), look.shell, 0, 0, -0.02));
  panel.add(mesh(slab(rounded(W - 0.2, H - 0.2, R - 0.1), 0.05, 0.02), M.glass, 0, 0, 0.012));
  const art = screen(9.6, 5.4, 0.1, 960, 540); art.group.position.z = 0.018; panel.add(art.group);
  for (const x of [-3.6, 3.6]) { const pin = mesh(new THREE.CapsuleGeometry(0.17, 1.9, 8, 32), look.disc, x, 0, -0.2); pin.rotation.z = Math.PI / 2; root.add(pin); }
  const made = device(root, { main, art }, press);
  /** 0: shut, 1: flat open. */
  made.hinge = (k) => { lid.rotation.x = Math.PI * (1 - k); };
  return made;
}

export function phone() {
  const root = new THREE.Group(), W = 4.4, H = 9.2;
  root.add(mesh(slab(rounded(W, H, 0.62), 0.46, 0.09), M.metal));
  root.add(mesh(slab(rounded(W - 0.07, H - 0.07, 0.585), 0.03, 0.01), M.glass, 0, 0, 0.012));
  const main = screen(4.12, 8.92, 0.5, 412, 892); main.group.position.z = 0.018; root.add(main.group);
  for (const [y, l] of [[1.9, 0.6], [0.6, 1.1]]) root.add(mesh(new THREE.CapsuleGeometry(0.05, l, 6, 16), M.metal, W / 2 + 0.005, y, -0.23));
  return device(root, { main });
}
