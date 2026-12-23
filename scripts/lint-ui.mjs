// UI lint: keeps one-offs out of components, so the look and the behaviour stay the same everywhere.
// Checked in every .svelte file and .css file under src/ (docs/ui.md has what to use instead):
//   colours     hex, rgb(), hsl() outside app.css, where the theme tokens are. color-mix() of tokens
//               is fine, and so is hsl() of a name's own hue (--h).
//   fontSizes   anything but a token, em/%, clamp() or a display size of 1.5rem or more.
//   radii       anything but a token, 0, 50% or 999px.
//   svgs        an <svg> outside src/lib/ui: icons come from ui/icons.ts. Drawn art is listed in ART.
//   dialogs     a role="dialog" without use:layer, so without the focus and controller handling.
//   progress    a progress bar of its own instead of ui/ProgressBar.
//   focusRings  a :focus-visible rule that draws its own outline.
//   formats     a size or date written by hand instead of with utils/format.ts.
// Existing debt is listed in scripts/ui-lint-baseline.json: a file may only go down. Run
// `npm run lint:ui -- --update` after removing some, so the baseline shrinks with it.
import { readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const baselinePath = join(root, "scripts/ui-lint-baseline.json");
const TOKEN_FILES = new Set(["src/app.css"]);
/** Pictures drawn from data, not icons. */
const ART = new Set(["src/lib/components/ConsoleArt.svelte", "src/lib/features/downloads/SpeedStrip.svelte"]);
const SHARED = /^src\/(app\.css|lib\/ui\/)/;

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

const COLOUR = /#[0-9a-fA-F]{3,8}\b|\brgba?\(|\bhsla?\((?!(?:calc\()?var\(--h\))/g;
const OK_FONT = /^(var\(--|clamp\(|inherit|[\d.]+(em|%)$)/;
const OK_RADIUS = /^(var\(--|0$|50%$|999px$|inherit$|calc\(var\(--)/;
const count = (text, pattern) => (text.match(pattern) ?? []).length;
const values = (text, property) => [...text.matchAll(new RegExp(`${property}:\\s*([^;}"]+)`, "g"))].map((m) => m[1].trim());

function problems(path, text) {
  const c = css(path, text);
  const markup = path.endsWith(".css") ? "" : text.replace(/<style[^>]*>[\s\S]*?<\/style>|<!--[\s\S]*?-->/g, "");
  const tokens = TOKEN_FILES.has(path);
  const shared = SHARED.test(path);
  return {
    colours: tokens ? 0 : count(c, COLOUR),
    fontSizes: tokens ? 0 : values(c, "font-size").filter((v) => !OK_FONT.test(v) && !(Number(/^([\d.]+)rem$/.exec(v)?.[1]) >= 1.5)).length,
    radii: values(c, "border-radius").filter((v) => !(OK_RADIUS.test(v) || v.split(/\s+/).every((part) => OK_RADIUS.test(part)))).length,
    svgs: shared || ART.has(path) ? 0 : count(markup, /<svg\b/g),
    dialogs: text.includes("use:layer") ? 0 : count(markup, /role="dialog"/g),
    progress: shared ? 0 : count(markup, /role="progressbar"/g),
    focusRings: shared ? 0 : count(c, /:focus-visible[^{}]*\{[^}]*outline:(?!\s*none)/g),
    formats: count(markup, /toLocaleDateString|\}\s?(?:GB|MB|KB)`/g),
  };
}

const counts = {};
for (const p of files(join(root, "src"))) {
  const rel = relative(root, p).replaceAll("\\", "/");
  const n = problems(rel, readFileSync(p, "utf8"));
  const found = Object.fromEntries(Object.entries(n).filter(([, times]) => times));
  if (Object.keys(found).length) counts[rel] = found;
}

if (process.argv.includes("--update")) {
  writeFileSync(baselinePath, JSON.stringify(Object.fromEntries(Object.keys(counts).sort().map((k) => [k, counts[k]])), null, 2) + "\n");
  console.log(`ui-lint baseline updated: ${Object.keys(counts).length} files with known one-off values.`);
  process.exit(0);
}

const baseline = JSON.parse(readFileSync(baselinePath, "utf8"));
const errors = [];
for (const [file, n] of Object.entries(counts)) {
  for (const [kind, times] of Object.entries(n)) {
    const allowed = baseline[file]?.[kind] ?? 0;
    if (times > allowed) errors.push(`${file}: ${times} one-off ${kind} (allowed ${allowed}). Use the shared parts and tokens in docs/ui.md.`);
  }
}
if (errors.length) {
  console.error(errors.join("\n"));
  process.exit(1);
}
const left = Object.values(counts).reduce((sum, n) => sum + Object.values(n).reduce((a, b) => a + b, 0), 0);
console.log(`ui-lint ok (${left} known one-off values left in the baseline).`);
