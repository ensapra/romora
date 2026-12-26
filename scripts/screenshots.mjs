// Takes the README screenshots from the web preview (showcase library with real box art, dark theme)
// and saves them as WebP in docs/screenshots/. Box art loads from GitHub, so run it online.
//
//   npm run build:preview
//   node scripts/screenshots.mjs            (SHOTS=port,store for only some)
//
// Needs Playwright's Chromium (`npx playwright install chromium`), or ROMORA_TEST_CHROMIUM set to one,
// and the Inter font. The games are the showcase library's: src/lib/api/mock/showcase.ts.
import { createServer } from "node:http";
import { readFile, mkdir, writeFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";

// require() rather than import, so a globally installed Playwright (NODE_PATH) works too.
const { chromium, devices } = createRequire(import.meta.url)("playwright");

const root = fileURLToPath(new URL("..", import.meta.url));
const site = join(root, "build-preview");
const out = join(root, "docs", "screenshots");
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".woff2": "font/woff2" };

const server = createServer(async (req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, "http://x").pathname)).replace(/^([/\\])+/, "");
  try {
    const body = await readFile(join(site, path || "index.html"));
    res.writeHead(200, { "content-type": types[extname(path)] ?? "application/octet-stream" }).end(body);
  } catch {
    res.writeHead(404).end();
  }
}).listen(0);
const base = `http://localhost:${server.address().port}/index.html`;

const desktop = { viewport: { width: 1280, height: 760 }, deviceScaleFactor: 2 };
const phone = { ...devices["Pixel 7"], viewport: { width: 412, height: 892 }, deviceScaleFactor: 2 };
const android = (model) => `Mozilla/5.0 (Linux; Android 15; ${model}) AppleWebKit/537.36 Chrome/140 Mobile Safari/537.36`;
const handheld = { viewport: { width: 960, height: 540 }, deviceScaleFactor: 2, hasTouch: true, userAgent: android("Odin3") };
// The lower screen of an AYN Thor.
const lower = { viewport: { width: 620, height: 540 }, deviceScaleFactor: 2, hasTouch: true, userAgent: android("AYN Thor") };

const wait = (p, ms = 1500) => p.waitForTimeout(ms);
const tab = (id) => (p) => p.locator(`[data-tab="${id}"]:visible`).first().click();
const card = (p, name) => p.locator("main").getByRole("button", { name }).first();
const gameInfo = (name) => async (p) => { await tab("library")(p); await wait(p); const c = card(p, name); await c.scrollIntoViewIfNeeded(); await c.click({ button: "right" }); };
const port = (name) => async (p) => { await tab("store")(p); await wait(p); await p.locator("main [data-card]", { hasText: name }).first().click(); };
const settings = (page) => async (p) => { await p.locator('button[aria-label="Settings"]:visible').first().click(); await wait(p, 800); await p.locator("button.page", { hasText: page }).first().click(); };
/** Starts these downloads through the Library, then shows the queue. */
const downloads = (...names) => async (p) => {
  await tab("library")(p);
  await wait(p);
  for (const name of names) {
    await card(p, new RegExp(`^Download ${name}`)).click();
    await p.getByRole("dialog").getByRole("button", { name: /^Download/ }).last().click();
    await wait(p, 900);
  }
  await tab("downloads")(p);
  await p.clock.runFor(178_000); // three minutes on: the speed graph is full
};
/** An Xbox controller, so the hints and the focus are the ones a controller shows. */
const press = async (p, button) => { for (const down of [true, false]) { await p.evaluate(([b, d]) => { window.__pad.buttons[b] = { pressed: d, touched: d, value: +d }; window.__pad.timestamp = performance.now(); }, [button, down]); await wait(p, 120); } await wait(p, 600); };
const RIGHT = 15;
const everyGame = { libraryGroup: "type" };

const shots = [
  { name: "home", ctx: desktop },
  { name: "store", ctx: { ...desktop, viewport: { width: 1280, height: 900 } }, act: tab("store") },
  { name: "library", ctx: desktop, prefs: everyGame, act: tab("library") },
  { name: "game", ctx: desktop, prefs: everyGame, act: gameInfo(/^Play The Legend of Zelda: Breath of the Wild/) },
  { name: "port", ctx: desktop, act: port("Wind Waker HD Recomp") },
  { name: "downloads", ctx: desktop, clock: true, prefs: everyGame, act: downloads("The Legend of Zelda: The Wind Waker HD", "Paper Mario", "The Legend of Zelda: Twilight Princess") },
  { name: "settings", ctx: desktop, act: settings("Store") },
  { name: "search", ctx: desktop, act: async (p) => { await p.keyboard.press("Control+k"); await p.keyboard.type("zelda"); } },
  { name: "handheld", ctx: handheld, pad: true, act: async (p) => { await press(p, RIGHT); await press(p, RIGHT); await press(p, RIGHT); } },
  { name: "two-screens", ctx: lower, pad: true, query: "&twoscreens", act: async (p) => { await press(p, RIGHT); await press(p, RIGHT); await press(p, RIGHT); }, finish: bothScreens },
  { name: "phone-library", ctx: phone, prefs: { ...everyGame, artFit: "crop", coverSize: 4 }, act: tab("library") },
  { name: "phone-store", ctx: phone, act: tab("store") },
  { name: "phone-game", ctx: phone, prefs: { ...everyGame, artFit: "crop", coverSize: 4 }, act: gameInfo(/^Play The Legend of Zelda: The Wind Waker HD/) },
];

/** The upper screen is Android's own (src-tauri/android/SecondScreen.kt), so it isn't in the
 * preview: it is laid out here with what Romora sent it, above the lower screen as captured. */
async function bothScreens(page, png) {
  const art = await page.evaluate(() => window.__gameArt);
  const both = await page.context().newPage();
  await both.setViewportSize({ width: 960, height: 1116 });
  await both.setContent(`<style>body{margin:0;background:transparent;font-family:Roboto,Inter,sans-serif;color:#fff}.s{position:absolute;overflow:hidden;border-radius:14px}
    .up{left:0;top:0;width:960px;height:540px;background:#0e1015}.up img{width:100%;height:100%;object-fit:cover}.up i{position:absolute;inset:auto 0 0;height:180px;background:linear-gradient(to top,#101014e6,transparent)}
    .up div{position:absolute;left:28px;right:28px;bottom:22px}.up b{display:block;font-weight:400;font-size:28px;line-height:1.17}.up span{font-size:14px;opacity:.8}.low{left:170px;top:576px;width:620px;height:540px}.low img{width:100%;height:100%}</style>
    <div class="s up"><img src="${art.wallpaper}"><i></i><div><b></b><span></span></div></div><div class="s low"><img src="data:image/png;base64,${png.toString("base64")}"></div>`);
  await both.evaluate(({ title, line }) => { document.querySelector("b").textContent = title; document.querySelector("span").textContent = line; return Promise.all([...document.images].map((i) => i.decode())); }, art);
  return both.screenshot({ omitBackground: true });
}

const only = process.env.SHOTS?.split(",");
const browser = await chromium.launch({ executablePath: process.env.ROMORA_TEST_CHROMIUM });
await mkdir(out, { recursive: true });
const queue = shots.filter((s) => !only || only.includes(s.name));
async function take(s) {
  const ctx = await browser.newContext({ ...s.ctx, colorScheme: "dark" });
  // thumbnails.libretro.com is the host the app uses; some networks block it, so fall back to the
  // same files on libretro-thumbnails' GitHub mirror.
  await ctx.route("https://thumbnails.libretro.com/**", async (route) => {
    try {
      await route.fulfill({ response: await route.fetch() });
    } catch {
      const [system, ...rest] = new URL(route.request().url()).pathname.slice(1).split("/");
      const url = `https://raw.githubusercontent.com/libretro-thumbnails/${decodeURIComponent(system).replace(/ /g, "_")}/master/${rest.join("/")}`;
      await route.fulfill({ response: await route.fetch({ url }) }).catch(() => route.abort());
    }
  });
  const page = await ctx.newPage();
  await page.addInitScript((prefs) => localStorage.setItem("romora-prefs", JSON.stringify(prefs)), s.prefs ?? {});
  if (s.pad)
    await page.addInitScript(() => {
      window.__pad = { id: "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)", index: 0, connected: true, mapping: "standard", timestamp: 0, axes: [0, 0, 0, 0], buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })) };
      Object.defineProperty(navigator, "getGamepads", { configurable: true, value: () => [window.__pad, null, null, null] });
    });
  if (s.clock) await page.clock.install();
  await page.goto(`${base}?showcase${s.query ?? ""}`);
  // The strip that says this is sample data is the preview's, not Romora's.
  await page.addStyleTag({ content: ".preview { display: none !important; } :root, body { --previewbar: 0px !important; }" });
  await page.waitForTimeout(1500);
  if (s.act) await s.act(page);
  // Covers, banners and wallpapers load from the web after the click.
  await page.waitForLoadState("networkidle").catch(() => {});
  await page.waitForTimeout(2500);
  if (!s.pad) await page.evaluate(() => (document.activeElement instanceof HTMLElement) && document.activeElement.blur());
  await page.mouse.move(0, 0);
  await page.waitForTimeout(900);
  const missing = await page.evaluate(() => [...document.images].filter((i) => i.checkVisibility() && i.complete && !i.naturalWidth && i.getBoundingClientRect().top < innerHeight).map((i) => i.src));
  if (missing.length) { console.error(`${s.name}: pictures that did not load:\n${missing.join("\n")}`); process.exitCode = 1; }
  const shot = await page.screenshot();
  const png = (s.finish ? await s.finish(page, shot) : shot).toString("base64");
  // Let the browser encode WebP: a tenth of the PNG size, no image tools needed.
  const webp = await page.evaluate(async (src) => {
    const img = new Image();
    img.src = `data:image/png;base64,${src}`;
    await img.decode();
    const c = document.createElement("canvas");
    c.width = img.width;
    c.height = img.height;
    c.getContext("2d").drawImage(img, 0, 0);
    return c.toDataURL("image/webp", 0.9).split(",")[1];
  }, png);
  await writeFile(join(out, `${s.name}.webp`), Buffer.from(webp, "base64"));
  console.log(`docs/screenshots/${s.name}.webp`);
  await ctx.close();
}
await Promise.all([1, 2].map(async () => { for (let s; (s = queue.shift()); ) await take(s); }));
await browser.close();
server.close();
