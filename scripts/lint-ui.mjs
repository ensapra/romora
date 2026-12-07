// UI style lint: keeps one-off values out of component styles, so the look stays consistent.
// Checked in every .svelte <style> block, style="" attribute and .css file under src/:
//   - colours: hex, rgb(), hsl() are only allowed where theme tokens are defined (app.css);
//     components use var(--…) (color-mix() of tokens is fine).
//   - font-size: a token (var(--font-…)), or em/%, clamp() or a display size of 1.5rem or more.
//   - border-radius: a token (var(--radius-…)), or 0, 50%, 999px.
// Existing debt is listed in scripts/ui-lint-baseline.json: a file may only go down. Run
// `npm run lint:ui -- --update` after removing some, so the baseline shrinks with it.
import { readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const baselinePath = join(root, "scripts/ui-lint-baseline.json");
const TOKEN_FILES = new Set(["src/app.css"]);

function* files(dir) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) yield* files(p);
    else if (/\.(svelte|css)$/.test(name)) yield p;
  }
}

/** The CSS of a file: whole .css files; a .svelte file's <style> blocks and style="" attributes. */
function css(path, text) {
  if (path.endsWith(".css")) return text;
  const blocks = [...text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]);
  const attrs = [...text.matchAll(/\sstyle="([^"]*)"/g)].map((m) => m[1]);
  return [...blocks, ...attrs].join("\n").replace(/\/\*[\s\S]*?\*\//g, "");
}

const COLOUR = /#[0-9a-fA-F]{3,8}\b|\b(?:rgba?|hsla?)\(/g;
const OK_FONT = /^(var\(--|clamp\(|inherit|[\d.]+(em|%)$)/;
const OK_RADIUS = /^(var\(--|0$|50%$|999px$|inherit$)/;

function problems(path, text) {
  const c = css(path, text);
  const out = { colours: 0, fontSizes: 0, radii: 0 };
  if (!TOKEN_FILES.has(path)) out.colours = (c.match(COLOUR) ?? []).length;
  for (const m of c.matchAll(/font-size:\s*([^;}"]+)/g)) {
    const v = m[1].trim();
    const rem = /^([\d.]+)rem$/.exec(v);
    if (!OK_FONT.test(v) && !(rem && Number(rem[1]) >= 1.5)) out.fontSizes++;
  }
  for (const m of c.matchAll(/border-radius:\s*([^;}"]+)/g)) {
    const v = m[1].trim();
    if (!v.split(/\s+/).every((part) => OK_RADIUS.test(part) || /^calc\(var\(--/.test(v))) out.radii++;
  }
  return out;
}

const counts = {};
for (const p of files(join(root, "src"))) {
  const rel = relative(root, p).replaceAll("\\", "/");
  const n = problems(rel, readFileSync(p, "utf8"));
  if (n.colours || n.fontSizes || n.radii) counts[rel] = n;
}

if (process.argv.includes("--update")) {
  writeFileSync(baselinePath, JSON.stringify(Object.fromEntries(Object.keys(counts).sort().map((k) => [k, counts[k]])), null, 2) + "\n");
  console.log(`ui-lint baseline updated: ${Object.keys(counts).length} files with known one-off values.`);
  process.exit(0);
}

const baseline = JSON.parse(readFileSync(baselinePath, "utf8"));
const errors = [];
for (const [file, n] of Object.entries(counts)) {
  const b = baseline[file] ?? { colours: 0, fontSizes: 0, radii: 0 };
  for (const k of ["colours", "fontSizes", "radii"]) {
    if (n[k] > b[k]) errors.push(`${file}: ${n[k]} raw ${k} (allowed ${b[k]}). Use the tokens in src/app.css (see docs/ui.md).`);
  }
}
if (errors.length) {
  console.error(errors.join("\n"));
  process.exit(1);
}
const left = Object.values(counts).reduce((s, n) => s + n.colours + n.fontSizes + n.radii, 0);
console.log(`ui-lint ok (${left} known one-off values left in the baseline).`);
