// Films the interface for the showcase: one folder of 2x frames per take, from the `?showcase`
// preview (docs/showcase.md).
//
//   npm run build:preview
//   node scripts/showcase/record.mjs            (all takes)
//   node scripts/showcase/record.mjs hand dual  (only some)
import { join } from "node:path";
import { serve } from "./serve.mjs";
import { film, openPage } from "./recorder.mjs";
import { root, takesDir } from "./paths.mjs";

const ANDROID = (model) => `Mozilla/5.0 (Linux; Android 15; ${model}) AppleWebKit/537.36 Chrome/140 Mobile Safari/537.36`;
export const devices = {
  desktop: { width: 1280, height: 720 },
  handheld: { width: 960, height: 540, touch: true, userAgent: ANDROID("Odin3") },
  // The lower screen of an AYN Thor.
  dual: { width: 620, height: 540, touch: true, userAgent: ANDROID("AYN Thor"), query: "&twoscreens" },
  phone: { width: 412, height: 892, touch: true, mobile: true, userAgent: ANDROID("Pixel 9") },
};
const FOCUS = "[data-card]:focus, :focus";

const takes = {
  // The welcome screen's own RomM step, on a device that hasn't been set up.
  connect: { on: "desktop", query: "&fresh", prefs: { "romora-preview-sources": "[]" }, async run(page, { start }) {
    await page.evaluate("[...document.querySelectorAll('.actions .primary')].at(-1).click()"); await page.pass(500);
    const t = await start();
    await t.roll(200);
    for (const c of "romm.home.lan") { await page.cdp("Input.insertText", { text: c }); await t.roll(50); }
    await t.roll(700);
    return t;
  } },
  // The whole library in one grid, then The Wind Waker HD from there to playing and back.
  journey: { on: "desktop", prefs: { "romora-prefs": { libraryGroup: "type", artFit: "crop", coverSize: 4 }, "romora-preview-speed": "260", "romora-preview-downloads": "1" }, async run(page, { start }) {
    await page.evaluate("__plug()");
    await tap(page, "RB");
    await page.evaluate("document.activeElement.blur()"); await page.pass(400);
    const t = await start();
    // Where every cover is, for the covers that fly in.
    t.note("cards", await page.evaluate(`[...document.querySelectorAll("[data-card]")].map((e) => { const r = e.getBoundingClientRect(), i = e.querySelector("img"); return { x: r.x, y: r.y, w: r.width, h: r.height, src: i?.currentSrc || i?.src, name: e.textContent.trim().slice(0, 60) }; }).filter((c) => c.y < 720)`));
    await t.roll(500);
    const there = `/Wind Waker HD$/.test(document.activeElement.getAttribute("aria-label"))`;
    const row = `document.activeElement.getBoundingClientRect().top`;
    await t.press("RIGHT", 80); await t.roll(220);
    const same = `(() => { const w = [...document.querySelectorAll("[data-card]")].find((e) => /Wind Waker HD$/.test(e.getAttribute("aria-label"))); return Math.abs(w.getBoundingClientRect().top - ${row}) < 20; })()`;
    for (let i = 0; i < 5 && !(await page.evaluate(same)); i++) { await t.press("DOWN", 80); await t.roll(220); }
    for (let i = 0; i < 8 && !(await page.evaluate(there)); i++) { await t.press("RIGHT", 80); await t.roll(170); }
    if (!(await page.evaluate(there))) throw new Error("The Wind Waker HD was never reached");
    await t.mark("picked", FOCUS); await t.roll(200);
    await t.press("Y", 80); await t.roll(900);
    await t.press("A", 80);
    const chosen = `!!document.activeElement?.matches("[data-chosen]") && /Wind Waker HD Recomp/.test(document.activeElement.textContent)`;
    for (let i = 0; i < 40 && !(await page.evaluate(chosen)); i++) await t.roll(50);
    if (!(await page.evaluate(chosen))) throw new Error("The port was never chosen");
    await t.mark("choice"); await t.roll(900);
    await t.press("A", 80);
    await t.mark("started");
    const ready = `(() => { const e = document.activeElement; return e?.matches("[data-primary]:not([aria-disabled=true])") && /^\\s*Play/.test(e.getAttribute("aria-label") ?? e.title ?? e.textContent); })()`;
    for (let i = 0; i < 200 && !(await page.evaluate(ready)); i++) {
      t.note("steps", await page.evaluate(`({ now: document.querySelector(".doing")?.textContent ?? "", levels: [...document.querySelectorAll(".steps .chip")].map((e) => parseFloat(e.style.getPropertyValue("--level")) || 0) })`));
      await t.roll(50);
    }
    if (!(await page.evaluate(ready))) throw new Error("Play never became ready");
    await t.mark("ready", FOCUS); await t.roll(900);
    await t.press("A", 80); await t.mark("played"); await t.roll(1200);
    // The game is on for a while; then it is closed, and its save goes to RomM.
    await page.pass(4600);
    await t.mark("closed"); await t.roll(3200);
    return t;
  } },
  // The Store from its top to its consoles.
  shelves: { on: "desktop", async run(page, { start }) {
    await page.evaluate("__plug()");
    for (const b of ["RB", "RB"]) await tap(page, b);
    const t = await start();
    await t.roll(700);
    await t.press("DOWN", 80); await t.roll(420);
    for (let i = 0; i < 3; i++) { await t.press("RIGHT", 60); await t.roll(200); }
    await t.press("DOWN", 80); await t.mark("emulators"); await t.roll(500);
    for (let i = 0; i < 2; i++) { await t.press("RIGHT", 60); await t.roll(200); }
    await t.roll(300);
    return t;
  } },
  // The Store, browsed: its ports, then its emulators.
  browse: { on: "desktop", async run(page, { start }) {
    await page.evaluate("__plug()");
    for (const b of ["RB", "RB"]) await tap(page, b);
    const t = await start(), at = (what) => page.evaluate(what);
    await t.roll(500);
    await t.press("DOWN", 80); await t.roll(420);
    for (let i = 0; i < 3; i++) { await t.press("RIGHT", 60); await t.roll(260); }
    await t.press("DOWN", 80); await t.mark("emulators"); await t.roll(500);
    for (let i = 0; i < 2; i++) { await t.press("RIGHT", 60); await t.roll(260); }
    await t.press("DOWN", 80); await t.mark("consoles"); await t.roll(600);
    const there = `/Nintendo 64/.test(document.activeElement?.textContent ?? "") || /Nintendo 64/.test(document.activeElement?.getAttribute("aria-label") ?? "")`;
    for (const b of ["LEFT", "LEFT", "LEFT", "LEFT", "DOWN", "RIGHT", "RIGHT", "RIGHT", "RIGHT", "RIGHT", "RIGHT"]) { if (await at(there)) break; await t.press(b, 60); await t.roll(200); }
    if (!(await at(there))) throw new Error("Nintendo 64 was never reached");
    await t.mark("console"); await t.roll(200);
    await t.press("A", 80); await t.mark("opened"); await t.roll(800);
    for (const b of ["RIGHT", "RIGHT", "RIGHT"]) { await t.press(b, 60); await t.roll(260); }
    await t.roll(1200);
    return t;
  } },
  // A port's own page, and installing it.
  port: { on: "desktop", prefs: { "romora-preview-speed": "3" }, async run(page, { start }) {
    await page.evaluate("__plug()");
    for (const b of ["RB", "RB", "DOWN", "RIGHT", "RIGHT", "RIGHT"]) await tap(page, b);
    const t = await start();
    await t.roll(300);
    await t.press("A", 80); await t.mark("opened"); await t.roll(1500);
    await t.press("A", 80); await t.mark("install"); await t.roll(3500);
    return t;
  } },
  // Scene 5: the handheld, by controller.
  hand: { on: "handheld", async run(page, { start }) {
    await page.evaluate("__plug()");
    // On the game whose save has just arrived.
    for (const b of ["LEFT", "RIGHT", "RIGHT"]) await tap(page, b);
    const t = await start();
    await t.mark("first", FOCUS);
    await t.roll(350);
    await t.press("LEFT", 90); await t.roll(500);
    await t.press("LEFT", 90); await t.roll(500);
    await t.press("RB", 90); await t.roll(550);
    await t.press("LB", 90); await t.roll(350);
    await t.press("RIGHT", 90); await t.roll(280);
    await t.press("RIGHT", 90); await t.roll(500);
    await t.mark("windwaker", FOCUS);
    await t.press("A", 120); await t.roll(1200);
    return t;
  } },
  // Scene 6: the lower screen, and the art it sends to the upper one.
  dual: { on: "dual", async run(page, { start }) {
    await page.evaluate("__plug()");
    // Each game once before: its art is known, as on a device that has been used.
    for (const b of ["RIGHT", "RIGHT", "LEFT", "LEFT"]) { await tap(page, b); await page.pass(700); }
    const t = await start();
    const art = async () => t.note("art", await page.evaluate("window.__gameArt"));
    const rollWithArt = async (ms) => { for (let i = 0; i < ms; i += 50) { await t.roll(50); await art(); } };
    await rollWithArt(1000);
    await t.press("RIGHT", 90); await rollWithArt(850);
    await t.press("RIGHT", 90); await rollWithArt(1500);
    return t;
  } },
  // Scene 7: the phone, by touch.
  phone: { on: "phone", prefs: { "romora-prefs": { libraryGroup: "type", artFit: "crop", coverSize: 4 } }, async run(page, { start }) {
    await page.evaluate(`document.querySelector('[data-tab="library"]:not([hidden])') && [...document.querySelectorAll('[data-tab="library"]')].find((e) => e.offsetParent).click()`);
    await page.pass(1500);
    await page.evaluate("document.activeElement?.blur()");
    const t = await start();
    await t.roll(300);
    await t.drag(206, 640, 330, 900); await t.roll(1100);
    return t;
  } },
};

async function tap(page, button) {
  const { BUTTON } = await import("./recorder.mjs");
  await page.evaluate(`__button(${BUTTON[button]}, true)`); await page.pass(100);
  await page.evaluate(`__button(${BUTTON[button]}, false)`); await page.pass(700);
}

const only = process.argv.slice(2);
const site = await serve(join(root, "build-preview"));
for (const [name, take] of Object.entries(takes).filter(([n]) => !only.length || only.includes(n))) {
  const { query = "", ...device } = devices[take.on];
  const page = await openPage({ url: `${site.url}/?${take.query === "&fresh" ? "" : "showcase"}${query}`, ...device, prefs: take.prefs });
  await page.pass(2000);
  const began = Date.now();
  const t = await take.run(page, { start: async () => {
    // Pictures load in real time, not in the page's: let every cover arrive and fade in first.
    for (let i = 0; i < 4; i++) { await new Promise((r) => setTimeout(r, 700)); await page.pass(300); }
    return film(page, join(takesDir, name));
  } });
  const n = await t.done({ width: device.width, height: device.height });
  await page.close();
  console.log(`${name}: ${n} frames (${(n / 60).toFixed(2)} s) in ${Math.round((Date.now() - began) / 1000)} s`);
}
site.close();
process.exit(0);
