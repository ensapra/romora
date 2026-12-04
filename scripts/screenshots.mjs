// Takes the README screenshots from the web preview (sample library with real box art, dark theme)
// and saves them
// as WebP in docs/screenshots/. Box art loads from GitHub, so run it online.
//
//   npm run build:preview
//   node scripts/screenshots.mjs
//
// Needs Playwright with Chromium (`npm i -D playwright && npx playwright install chromium`).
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
const phone = devices["Pixel 7"];
const tab = (id) => (p) => p.locator(`[data-tab="${id}"]`).first().click();

const shots = [
  { name: "home", ctx: desktop },
  { name: "library", ctx: desktop, act: tab("library") },
  { name: "game", ctx: desktop, act: (p) => p.locator('button[aria-label="Game info"]').first().click({ force: true }) },
  { name: "store", ctx: desktop, act: tab("store") },
  { name: "search", ctx: desktop, act: async (p) => { await p.keyboard.press("Control+k"); await p.keyboard.type("zelda"); } },
  { name: "welcome", ctx: desktop, welcome: true },
  { name: "phone-home", ctx: phone },
  { name: "phone-library", ctx: phone, act: tab("library") },
];

const browser = await chromium.launch();
await mkdir(out, { recursive: true });
for (const s of shots) {
  const ctx = await browser.newContext({ ...s.ctx, colorScheme: "dark" });
  const page = await ctx.newPage();
  // `?demo` skips the welcome screen in the mock backend.
  await page.goto(s.welcome ? base : `${base}?demo`);
  await page.addStyleTag({ content: ".preview { display: none !important; }" });
  await page.waitForTimeout(1500);
  if (s.act) await s.act(page);
  await page.evaluate(() => (document.activeElement instanceof HTMLElement) && document.activeElement.blur());
  await page.waitForTimeout(900);
  const png = (await page.screenshot()).toString("base64");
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
await browser.close();
server.close();
