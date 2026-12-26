// The studio: a lit 3D set, its moving background and its camera. One unit is 100 CSS pixels of a
// device's screen.
import * as THREE from "three";

const asked = new URLSearchParams(location.search), size = Number(asked.get("size") ?? 1);
// Edges are smoothed by the many moments of a frame (below); a draft of one moment needs the hardware's.
export const renderer = new THREE.WebGLRenderer({ antialias: Number(asked.get("quality") ?? 4) < 3, preserveDrawingBuffer: true });
renderer.setSize(1920 * size, 1080 * size, false);
renderer.outputColorSpace = THREE.SRGBColorSpace;
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1;
document.getElementById("world").append(renderer.domElement);

export const scene = new THREE.Scene();
export const camera = new THREE.PerspectiveCamera(26, 1920 / 1080, 0.5, 200);
const HALF = Math.tan((13 * Math.PI) / 180);
/** How far the camera stands for a device to be drawn at scale `s` (1: its screen's own size). */
export const distance = (s) => 1080 / (2 * HALF * 100 * s);

// ── Light ─────────────────────────────────────────────────────────────────────────────────────
// Reflections come from a dark room with softboxes, as in a product photograph: white from above, and
// two coloured ones from the sides, which `paint` sets to the colours of the game on show.
let repaint;
{
  const room = new THREE.Scene();
  room.background = new THREE.Color(0x0b0d12);
  // Each softbox is brightest in its middle and falls off to its edges, so highlights have no hard rim.
  const fall = document.createElement("canvas"); fall.width = fall.height = 128;
  const g = fall.getContext("2d"), px = g.createImageData(128, 128);
  for (let y = 0; y < 128; y++) for (let x = 0; x < 128; x++) {
    const e = (v) => { v = Math.min(1, (0.5 - Math.abs(v / 127 - 0.5)) * 3.4); return v * v * (3 - 2 * v); };
    const v = 255 * e(x) * e(y), i = (y * 128 + x) * 4; px.data[i] = px.data[i + 1] = px.data[i + 2] = v; px.data[i + 3] = 255;
  }
  g.putImageData(px, 0, 0);
  const map = new THREE.CanvasTexture(fall);
  const box = (x, y, z, w, h, power, tint = 0xffffff) => {
    const m = new THREE.Mesh(new THREE.PlaneGeometry(w, h), new THREE.MeshBasicMaterial({ map, color: new THREE.Color(tint).multiplyScalar(power), side: THREE.DoubleSide, blending: THREE.AdditiveBlending, depthWrite: false }));
    m.position.set(x, y, z); m.lookAt(0, 0, 0); room.add(m);
    return m;
  };
  box(-3, 11, 2, 15, 3, 3);                    // overhead
  const left = [box(-12, 2, 1, 4, 16, 1), box(-7, 5, -12, 12, 7, 1)], right = [box(12, 1, -1, 4, 16, 1), box(8, -3, -12, 12, 7, 1)];
  const low = box(6, -10, 4, 16, 5, 1);
  box(4, 5, 13, 9, 5, 0.25);                     // front fill
  const pmrem = new THREE.PMREMGenerator(renderer);
  // Light adds up, so the room is taken once without the coloured softboxes and once with each colour's,
  // in white; `repaint` only mixes the three.
  const all = room.children.slice(), lit = (boxes) => { for (const m of all) m.visible = boxes.some(([b]) => b === m); for (const [m, power] of boxes) if (power) m.material.color.setScalar(power); return pmrem.fromScene(room, 0.02).texture; };
  const plain = lit(all.filter((m) => m !== low && ![...left, ...right].includes(m)).map((m) => [m]));
  room.background = new THREE.Color(0);
  const ofA = lit(left.map((m) => [m, 34])), ofB = lit([...right.map((m) => [m, 34]), [low, 7]]);
  // A cube map with a level for each roughness, written the way the generator writes its own (its
  // private parts: check here when three.js is updated).
  const mixed = pmrem._allocateTarget(), mixer = pmrem._ggxMaterial.clone();
  mixer.uniforms = { plain: { value: plain }, ofA: { value: ofA }, ofB: { value: ofB }, a: { value: new THREE.Vector3() }, b: { value: new THREE.Vector3() }, lod: { value: 0 } };
  mixer.fragmentShader = `varying vec3 vWorldDirection; uniform samplerCube plain, ofA, ofB; uniform vec3 a, b; uniform float lod;
    void main(){ vec3 d = normalize(vWorldDirection); gl_FragColor = vec4(textureLod(plain, d, lod).rgb + textureLod(ofA, d, lod).rgb * pow(a, vec3(2.2)) + textureLod(ofB, d, lod).rgb * pow(b, vec3(2.2)), 1.); }`;
  let was = "";
  repaint = (a, b) => {
    const now = [...a, ...b].map((v) => v.toFixed(3)).join();
    if (now === was) return;
    was = now;
    mixer.uniforms.a.value.set(...a); mixer.uniforms.b.value.set(...b);
    const to = renderer.getRenderTarget(), clear = renderer.autoClear;
    renderer.autoClear = true;
    for (let lod = 0; lod < mixed.texture.mipmaps.length; lod++) { mixer.uniforms.lod.value = lod; mixer.uniformsNeedUpdate = true; pmrem._cubeMapGenerator.render(mixed, lod, mixer); }
    renderer.setRenderTarget(to); renderer.autoClear = clear;
    scene.environment = mixed.texture;
  };
}
const key = new THREE.DirectionalLight(0xffffff, 1.1);
key.position.set(-7, 12, 10);
key.castShadow = true;
key.shadow.mapSize.set(2048, 2048);
key.shadow.bias = -0.0005; key.shadow.normalBias = 0.03;
Object.assign(key.shadow.camera, { left: -13, right: 13, top: 13, bottom: -13, near: 1, far: 50 });
scene.add(key, key.target);
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = THREE.PCFSoftShadowMap;

// ── Background ────────────────────────────────────────────────────────────────────────────────
// Slow folds of light in the film's greys, tinted by the colours of the game on show. `veil` draws it
// again over the devices: whole, to fade them, or only from `floor` down, behind a caption.
const folds = `
  uniform float t; uniform vec3 tint, tint2; uniform vec2 shift;
  float hash(vec2 p){ return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
  vec3 folds(vec2 v){
    vec2 p = (v - .5) * vec2(1.7778, 1.) + shift;
    // Two lamps behind the set, one of each colour, wandering slowly.
    vec2 la = vec2(-.62 + .10 * sin(t * .5), .22 + .08 * sin(t * .37 + 1.)), lb = vec2(.66 + .10 * sin(t * .43 + 2.), -.12 + .10 * sin(t * .33));
    vec2 da = (p - la) * mat2(.86, .5, -.5, .86) * vec2(1., 1.5), db = (p - lb) * mat2(.86, -.5, .5, .86) * vec2(1., 1.4);
    vec3 a = pow(tint, vec3(2.2)), b = pow(tint2, vec3(2.2));
    vec3 c = vec3(.0026, .0032, .0040) + a * (.036 * exp(-dot(da, da) * 5.4) + .0018 * exp(-dot(da, da) * .7)) + b * (.045 * exp(-dot(db, db) * 5.2) + .0018 * exp(-dot(db, db) * .7));
    // A soft fold of light across, where the lamp's edge falls on the backdrop.
    float e = p.y - p.x * .42 - .10 - .05 * sin(t * .4);
    c += mix(a, b, smoothstep(-.7, .7, p.x)) * smoothstep(-.16, .14, e) * exp(-max(e, 0.) * 3.2) * .016 * exp(-p.x * p.x * .7);
    c = pow(c, vec3(1. / 2.2));
    return c + (hash(gl_FragCoord.xy + fract(t) * 61.) - .5) / 140.;
  }`;
export const background = { t: { value: 0 }, tint: { value: new THREE.Vector3(0.1, 0.12, 0.16) }, tint2: { value: new THREE.Vector3(0.1, 0.12, 0.16) }, shift: { value: new THREE.Vector2() } };
const sheet = (order, uniforms, alpha, transparent) => {
  const m = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), new THREE.ShaderMaterial({
    depthTest: false, depthWrite: false, toneMapped: false, transparent, uniforms: { ...background, ...uniforms },
    vertexShader: "varying vec2 v; void main(){ v = uv; gl_Position = vec4(position.xy, 0., 1.); }",
    fragmentShader: `varying vec2 v; uniform float all, band; ${folds} void main(){ gl_FragColor = vec4(folds(v), ${alpha}); }`,
  }));
  m.frustumCulled = false; m.renderOrder = order; scene.add(m);
  return m;
};
sheet(-10, {}, "1.", false);
/** Lights the set in two colours, each [r, g, b] as on a screen. */
export function paint(a, b) { background.tint.value.set(...a); background.tint2.value.set(...b); repaint(a, b); }
const over = sheet(8, { all: { value: 0 }, band: { value: 0 } }, "max(all, band * smoothstep(.285, .215, v.y))", true);
export function veil(all, band) { over.material.uniforms.all.value = all; over.material.uniforms.band.value = band; over.visible = all + band > 0.001; }

/** Puts the camera at x, y, z looking straight ahead; the light follows it. */
export function shoot(x, y, z, aim = 0) {
  camera.position.set(x, y, z); camera.rotation.set(0, 0, 0);
  key.position.set(x - 7, y + 12, aim + 10); key.target.position.set(x, y, aim);
  focus = z - aim;
}

// ── Exposure ──────────────────────────────────────────────────────────────────────────────────
// A frame is the mean of several renders, each a moment later while the shutter is open, from
// another point of the lens and with the light from another point of the softbox: motion blur, depth
// of field, soft shadows and clean edges, as a camera has them.
let focus = 20;
const W = 1920 * size, H = 1080 * size, LENS = 0.045;
const target = (w, h) => new THREE.WebGLRenderTarget(w, h, { type: THREE.HalfFloatType, depthBuffer: false });
const sum = target(W, H), glow = [target(W / 4, H / 4), target(W / 4, H / 4)];
const taken = new THREE.FramebufferTexture(W, H); taken.minFilter = taken.magFilter = THREE.NearestFilter;
const flatCamera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1), flatScene = new THREE.Scene();
const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2)); quad.frustumCulled = false; flatScene.add(quad);
const pass = (uniforms, body, more = {}) => new THREE.ShaderMaterial({ depthTest: false, depthWrite: false, toneMapped: false, uniforms, ...more,
  vertexShader: "varying vec2 v; void main(){ v = uv; gl_Position = vec4(position.xy, 0., 1.); }", fragmentShader: `varying vec2 v; ${body}` });
const add = pass({ map: { value: taken }, part: { value: 1 } }, "uniform sampler2D map; uniform float part; void main(){ gl_FragColor = vec4(pow(texture2D(map, v).rgb, vec3(2.2)) * part, part); }", { blending: THREE.CustomBlending, blendSrc: THREE.OneFactor, blendDst: THREE.OneFactor, transparent: true });
// Only what is brighter than paper glows: lit screens and lamps, not the light on a shell.
const small = pass({ map: { value: null }, px: { value: new THREE.Vector2(1 / W, 1 / H) } }, `uniform sampler2D map; uniform vec2 px;
  void main(){ vec3 c = vec3(0.); for (int y = 0; y < 4; y++) for (int x = 0; x < 4; x++) c += texture2D(map, v + (vec2(x, y) - 1.5) * px).rgb; c /= 16.;
    float l = max(c.r, max(c.g, c.b)); gl_FragColor = vec4(c * smoothstep(.35, 1., l), 1.); }`);
const blur = pass({ map: { value: null }, step: { value: new THREE.Vector2() } }, `uniform sampler2D map; uniform vec2 step;
  void main(){ vec3 c = vec3(0.); float n = 0.; for (int i = -20; i <= 20; i++) { float w = exp(-float(i * i) / 130.); c += texture2D(map, v + step * float(i)).rgb * w; n += w; } gl_FragColor = vec4(c / n, 1.); }`);
const develop = pass({ map: { value: sum.texture }, glow: { value: glow[1].texture }, t: { value: 0 } }, `uniform sampler2D map, glow; uniform float t;
  float hash(vec2 p){ return fract(sin(dot(p, vec2(12.9898, 78.233))) * 43758.5453); }
  void main(){ vec3 c = texture2D(map, v).rgb + texture2D(glow, v).rgb * .13; c = pow(c, vec3(1. / 2.2)); gl_FragColor = vec4(c + (hash(gl_FragCoord.xy + fract(t) * 91.) - .5) / 200., 1.); }`);
const draw = (material, to) => { quad.material = material; renderer.setRenderTarget(to); renderer.render(flatScene, flatCamera); };
const halton = (i, b) => { let f = 1, r = 0; while (i > 0) { f /= b; r += f * (i % b); i = Math.floor(i / b); } return r; };
/** Takes the frame at `t`: `pose(t)` sets everything up for a moment, `samples` is how many. */
export function expose(t, pose, samples) {
  renderer.setClearColor(0, 0); renderer.setRenderTarget(sum); renderer.clear();
  renderer.autoClear = false;
  for (let i = samples - 1; i >= 0; i--) {
    pose(t + (samples > 1 ? (i / samples) * (0.5 / 60) : 0));
    const a = halton(i + 1, 2) - 0.5, b = halton(i + 1, 3) - 0.5, turn = 2.399963 * i, r = Math.sqrt((i + 0.5) / samples) * (samples > 1);
    const lx = Math.cos(turn) * r * LENS, ly = Math.sin(turn) * r * LENS;
    // Shifting the lens and the picture together keeps the plane in focus where it is.
    const px = (100 * size * 23.4) / focus;
    camera.position.x += lx; camera.position.y += ly;
    camera.setViewOffset(W, H, a - lx * px, b + ly * px, W, H);
    key.position.x += Math.cos(turn * 1.7) * r * 1.5; key.position.y += Math.sin(turn * 1.7) * r * 1.5;
    renderer.setRenderTarget(null); renderer.clear(); renderer.render(scene, camera);
    renderer.copyFramebufferToTexture(taken);
    add.uniforms.part.value = 1 / samples; draw(add, sum);
  }
  camera.clearViewOffset();
  small.uniforms.map.value = sum.texture; draw(small, glow[1]);
  blur.uniforms.map.value = glow[1].texture; blur.uniforms.step.value.set(4 / W, 0); draw(blur, glow[0]);
  blur.uniforms.map.value = glow[0].texture; blur.uniforms.step.value.set(0, 4 / H); draw(blur, glow[1]);
  develop.uniforms.t.value = t; draw(develop, null);
  renderer.setRenderTarget(null); renderer.autoClear = true;
}
export { THREE };
