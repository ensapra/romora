// Records the web preview one exact 1/60 s step at a time, at 2x: the real interface, its own
// animations and its own scrolling, with none of a live recording's dropped frames.
//
// The page's clock and timers move only when told to, and its CSS and Web Animations and smooth
// scrolls are moved by the same step. Pictures are waited for between steps.
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { createServer } from "node:http";
import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { cacheDir, headlessShell } from "./paths.mjs";

const STEP = 1000 / 60;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** Runs in the page before anything else: a clock that only `__tick` moves, and a controller. */
function pageSetup(prefs) {
  const startDate = Date.now();
  let now = 0, next = 1;
  const timers = new Map();
  let frames = new Map();
  performance.now = () => now;
  const RealDate = Date;
  window.Date = class extends RealDate {
    constructor(...a) { a.length ? super(...a) : super(startDate + now); }
    static now() { return startDate + now; }
  };
  const add = (fn, ms, args, every) => { timers.set(next, { fn, at: now + Math.max(1, +ms || 1), args, every }); return next++; };
  window.setTimeout = (fn, ms, ...args) => add(fn, ms, args, 0);
  window.setInterval = (fn, ms, ...args) => add(fn, ms, args, Math.max(1, +ms || 1));
  window.clearTimeout = window.clearInterval = (id) => void timers.delete(id);
  window.requestAnimationFrame = (fn) => { frames.set(next, fn); return next++; };
  window.cancelAnimationFrame = (id) => void frames.delete(id);
  // Lets promises and pending messages run. (A real timeout is slowed down in a page nobody sees.)
  const line = new MessageChannel(), waiting = [];
  line.port1.onmessage = () => waiting.shift()();
  const turn = () => new Promise((r) => { waiting.push(r); line.port2.postMessage(0); });
  // Animations are held, and moved along with the clock.
  const held = new WeakMap();
  const stepAnimations = (ms) => {
    for (const a of document.getAnimations()) {
      const at = held.get(a);
      if (at === undefined) { a.pause(); held.set(a, 0); a.currentTime = 0; continue; }
      const to = at + ms * (a.playbackRate || 1);
      held.set(a, to);
      const end = a.effect?.getComputedTiming().endTime ?? 0;
      if (to >= end) a.finish(); else a.currentTime = to;
    }
  };
  // Chromium's smooth scrolling runs on its own clock, so it is done here: same places, same length.
  const scrolls = new Map();
  const ease = (t) => (t < 0.5 ? 4 * t ** 3 : 1 - (-2 * t + 2) ** 3 / 2);
  const stepScrolls = () => {
    for (const [el, s] of scrolls) {
      const t = Math.min(1, (now - s.start) / s.ms);
      el.scrollLeft = s.x + (s.tx - s.x) * ease(t);
      el.scrollTop = s.y + (s.ty - s.y) * ease(t);
      if (t >= 1) { scrolls.delete(el); el.style.scrollSnapType = s.snap; }
    }
  };
  const glide = (els, jump) => {
    const from = els.map((el) => [el.scrollLeft, el.scrollTop]);
    jump();
    els.forEach((el, i) => {
      const [x, y] = from[i], tx = el.scrollLeft, ty = el.scrollTop;
      if (tx === x && ty === y) return;
      const snap = scrolls.get(el)?.snap ?? el.style.scrollSnapType;
      el.style.scrollSnapType = "none";
      el.scrollLeft = x; el.scrollTop = y;
      scrolls.set(el, { x, y, tx, ty, start: now, snap, ms: Math.min(700, 180 + 6 * Math.sqrt(Math.hypot(tx - x, ty - y)) * 2) });
    });
  };
  const parents = (el) => { const list = []; for (let e = el.parentElement; e; e = e.parentElement) if (e.scrollHeight > e.clientHeight || e.scrollWidth > e.clientWidth) list.push(e); return list; };
  const into = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = function (o) {
    if (o?.behavior !== "smooth") return into.call(this, o);
    glide(parents(this), () => into.call(this, { ...o, behavior: "instant" }));
  };
  for (const name of ["scrollTo", "scrollBy"]) {
    const el = Element.prototype[name], win = window[name];
    Element.prototype[name] = function (o, ...rest) { return o?.behavior === "smooth" ? glide([this], () => el.call(this, { ...o, behavior: "instant" })) : el.call(this, o, ...rest); };
    window[name] = (o, ...rest) => (o?.behavior === "smooth" ? glide([document.scrollingElement], () => win.call(window, { ...o, behavior: "instant" })) : win.call(window, o, ...rest));
  }
  window.__tick = async (ms) => {
    const until = now + ms;
    for (;;) {
      let due = null;
      for (const [id, t] of timers) if (t.at <= until && (!due || t.at < due[1].at)) due = [id, t];
      if (!due) break;
      const [id, t] = due;
      now = Math.max(now, t.at);
      if (t.every) t.at += t.every; else timers.delete(id);
      if (typeof t.fn === "function") t.fn(...t.args);
      await turn();
    }
    now = until;
    stepAnimations(ms);
    stepScrolls();
    const batch = frames;
    frames = new Map();
    for (const fn of batch.values()) fn(now);
    await turn();
    // One that has just begun waits for the next step: taking the picture is longer than it lasts.
    stepAnimations(0);
  };
  const pad = { id: "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)", index: 0, connected: true, mapping: "standard", timestamp: 0, axes: [0, 0, 0, 0], buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })) };
  let plugged = false;
  Object.defineProperty(navigator, "getGamepads", { configurable: true, value: () => [plugged ? pad : null, null, null, null] });
  window.__plug = () => { plugged = true; };
  window.__button = (b, down) => { pad.buttons[b] = { pressed: down, touched: down, value: down ? 1 : 0 }; pad.timestamp = now + 1; };
  if (prefs && location.protocol.startsWith("http")) for (const [k, v] of Object.entries(prefs)) localStorage.setItem(k, typeof v === "string" ? v : JSON.stringify(v));
  document.addEventListener("DOMContentLoaded", () => {
    const style = document.createElement("style");
    // The strip that says this is sample data is the preview's, not Romora's.
    style.textContent = ".preview{display:none!important}:root,body{--previewbar:0px!important}";
    document.head.append(style);
  });
}

/** A picture from the web, kept on disk so every recording is the same. */
const loading = new Map();
export function picture(url) {
  if (!loading.has(url)) loading.set(url, fetchPicture(url));
  return loading.get(url);
}
async function fetchPicture(url) {
  const file = join(cacheDir, createHash("sha1").update(url).digest("hex"));
  try { return { ...JSON.parse(await readFile(`${file}.json`, "utf8")), body: await readFile(file) }; } catch {}
  let from = url;
  // The host the app uses; some networks block it, and GitHub has the same files.
  if (url.startsWith("https://thumbnails.libretro.com/")) {
    const [system, ...rest] = new URL(url).pathname.slice(1).split("/");
    from = `https://raw.githubusercontent.com/libretro-thumbnails/${decodeURIComponent(system).replace(/ /g, "_")}/master/${rest.join("/")}`;
  }
  const res = await fetch(from, { headers: { "user-agent": "Mozilla/5.0" }, signal: AbortSignal.timeout(30_000) }).catch(() => null);
  const body = res?.ok ? Buffer.from(await res.arrayBuffer()) : Buffer.alloc(0);
  const ext = from.split(/[?#]/)[0].split(".").pop();
  const meta = { status: res?.status ?? 504, type: ext === "svg" ? "image/svg+xml" : ext === "png" ? "image/png" : "image/jpeg" };
  if (res?.ok) { await mkdir(cacheDir, { recursive: true }); await writeFile(file, body); await writeFile(`${file}.json`, JSON.stringify(meta)); }
  else console.warn(`  missing picture (${meta.status}): ${url}`);
  return { ...meta, body };
}

let server;

function pictureServer() {
  server ??= new Promise((resolve) => {
    const http = createServer(async (req, res) => {
      const a = await picture(decodeURIComponent(req.url.slice(2)));
      res.writeHead(a.status, { "content-type": a.type, "access-control-allow-origin": "*", "cache-control": "max-age=3600" }).end(a.body);
    });
    http.unref();
    http.listen(0, "127.0.0.1", () => resolve(`http://127.0.0.1:${http.address().port}`));
  });
  return server;
}

/** Starts a browser with one page of `width`x`height` CSS pixels, drawn at `scale`. */
export async function openPage({ url, width, height, scale = 2, userAgent, touch = false, mobile = false, prefs = {}, clock = true }) {
  const profile = join(tmpdir(), `romora-showcase-${process.pid}-${Math.random().toString(36).slice(2)}`);
  const child = spawn(headlessShell(), [
    "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-sandbox", "--hide-scrollbars", "--mute-audio", "--disable-dev-shm-usage",
    "--allow-file-access-from-files", "--font-render-hinting=none",
    "--force-color-profile=srgb", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", `--force-device-scale-factor=${scale}`, "about:blank",
  ], { stdio: ["ignore", "ignore", "pipe"] });
  const stop = () => child.kill();
  process.once("exit", stop);
  const endpoint = await new Promise((resolve, reject) => {
    let text = "";
    child.stderr.on("data", (d) => { text += d; const m = /listening on (ws:\S+)/.exec(text); if (m) resolve(m[1]); });
    child.on("exit", () => reject(new Error(`Chromium did not start:\n${text}`)));
  });
  const ws = new WebSocket(endpoint);
  await new Promise((r, j) => { ws.onopen = r; ws.onerror = j; });
  let id = 0;
  const calls = new Map(), listeners = [];
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data);
    if (m.id) { const c = calls.get(m.id); calls.delete(m.id); m.error ? c.reject(new Error(`${c.method}: ${m.error.message}`)) : c.resolve(m.result); }
    else for (const l of listeners) l(m);
  };
  const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => { calls.set(++id, { resolve, reject, method }); ws.send(JSON.stringify({ id, method, params, sessionId })); });
  const { targetId } = await send("Target.createTarget", { url: "about:blank", width, height });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const cdp = (method, params) => send(method, params, sessionId);

  const pending = new Map();
  const errors = [];
  listeners.push((m) => {
    if (m.sessionId !== sessionId) return;
    const p = m.params;
    if (m.method === "Network.requestWillBeSent") pending.set(p.requestId, p.request.url);
    if (m.method === "Network.loadingFinished" || m.method === "Network.loadingFailed") pending.delete(p.requestId);
    if (m.method === "Runtime.exceptionThrown") errors.push(p.exceptionDetails.exception?.description ?? p.exceptionDetails.text);
    // The debugging socket stalls on big pictures, so Chromium gets them from this process over HTTP.
    if (m.method === "Fetch.requestPaused")
      void pictureServer().then((base) => cdp("Fetch.continueRequest", { requestId: p.requestId, url: `${base}/?${encodeURIComponent(p.request.url)}` })).catch(() => {});
  });
  await cdp("Page.enable"); await cdp("Runtime.enable"); await cdp("Network.enable");
  await cdp("Fetch.enable", { patterns: [{ urlPattern: "https://*" }] });
  await cdp("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "dark" }, ...(touch ? [{ name: "pointer", value: "coarse" }, { name: "hover", value: "none" }] : [])] });
  if (userAgent) await cdp("Emulation.setUserAgentOverride", { userAgent });
  if (touch) await cdp("Emulation.setTouchEmulationEnabled", { enabled: true });
  if (mobile) await cdp("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: scale, mobile: true });
  if (clock) await cdp("Page.addScriptToEvaluateOnNewDocument", { source: `(${pageSetup})(${JSON.stringify(prefs)})` });

  const evaluate = async (fn, ...args) => {
    const r = await cdp("Runtime.evaluate", { expression: typeof fn === "string" ? fn : `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };
  const quiet = async (limit = 8_000) => {
    const end = Date.now() + limit;
    while (pending.size && Date.now() < end) await sleep(4);
    for (const [id, url] of pending) { console.warn(`  never finished: ${url.slice(0, 160)}`); pending.delete(id); }
  };
  /** One step of time and one drawn frame; `shot` answers its picture. */
  const frame = async (shot = false, quality = 95) => {
    await evaluate(`__tick(${STEP})`);
    await quiet();
    if (!shot) return null;
    const r = await cdp("Page.captureScreenshot", { ...(quality ? { format: "jpeg", quality } : { format: "png" }), optimizeForSpeed: true });
    return Buffer.from(r.data, "base64");
  };
  await cdp("Page.navigate", { url });
  for (let i = 0; i < 400 && !(await evaluate(`location.href!=='about:blank' && document.readyState==='complete' && (!!window.__tick || ${!clock})`).catch(() => false)); i++) { await sleep(25); }
  return {
    cdp, evaluate, frame, errors, quiet,
    /** Lets time pass without recording. */
    async pass(ms) { for (let t = 0; t < ms; t += STEP) await frame(); },
    async close() { ws.close(); process.off("exit", stop); child.kill(); await sleep(150); await rm(profile, { recursive: true, force: true, maxRetries: 5 }).catch(() => {}); },
  };
}

export const BUTTON = { A: 0, B: 1, X: 2, Y: 3, LB: 4, RB: 5, UP: 12, DOWN: 13, LEFT: 14, RIGHT: 15 };

/** A page being filmed into `dir`: numbered frames, and what was pressed when. */
export async function film(page, dir) {
  await rm(dir, { recursive: true, force: true });
  await mkdir(dir, { recursive: true });
  let n = 0, last = null, before = null;
  const events = [], marks = {};
  const files = [];
  const roll = async (ms) => {
    for (let i = Math.round(ms / STEP); i > 0; i--) {
      const jpg = await page.frame(true);
      // An unchanged frame points at the one before.
      if (!before || !jpg.equals(before)) await writeFile(join(dir, (last = `${String(n).padStart(4, "0")}.jpg`)), jpg);
      before = jpg;
      files.push(last);
      n++;
    }
  };
  return {
    roll,
    get frames() { return n; },
    /** Presses a button for `ms`, noting when it went down and up. */
    async press(name, ms = 110) {
      events.push({ frame: n, button: name, down: true });
      await page.evaluate(`__button(${BUTTON[name]}, true)`);
      await roll(ms);
      events.push({ frame: n, button: name, down: false });
      await page.evaluate(`__button(${BUTTON[name]}, false)`);
    },
    /** Drags a finger up or down the page, slowing to a stop, and notes where it is. */
    async drag(x, from, to, ms) {
      const steps = Math.round(ms / STEP), at = (i) => from + (to - from) * (1 - (1 - i / steps) ** 3);
      const touch = (type, y) => page.cdp("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x, y }] });
      await touch("touchStart", from);
      for (let i = 1; i <= steps; i++) {
        await touch("touchMove", at(i));
        (marks.finger ??= []).push({ frame: n, x, y: at(i) });
        await roll(STEP);
      }
      await touch("touchEnd");
    },
    /** Notes this moment, with where `selector` is on the screen (CSS pixels). */
    async mark(name, selector) {
      marks[name] = { frame: n, ...(selector && { box: await page.evaluate((s) => { const r = document.querySelector(s)?.getBoundingClientRect(); return r ? { x: r.x, y: r.y, w: r.width, h: r.height } : null; }, selector) }) };
    },
    note(name, value) { (marks[name] ??= []).push({ frame: n, value }); },
    async done(size) {
      await writeFile(join(dir, "take.json"), JSON.stringify({ ...size, frames: files, events, marks }));
      if (page.errors.length) throw new Error(`The page reported errors:\n${page.errors.join("\n")}`);
      return n;
    },
  };
}
