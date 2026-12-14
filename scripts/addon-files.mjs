#!/usr/bin/env node
// Writes the SHA-256 of every file of an Addon into its addon.json `files`, so Romora can
// check each file it installs. Usage: node scripts/addon-files.mjs addons/<id> [...]
// With --check, fails instead of writing when a hash is out of date (used by CI).
// Changed files also raise the patch version: players' apps only take a newer version
// (an unchanged version would keep the old files and the old list).
import { createHash } from "node:crypto";
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join, relative, sep } from "node:path";

const args = process.argv.slice(2);
const check = args.includes("--check");
const dirs = args.filter((a) => a !== "--check");
if (!dirs.length) {
  console.error("usage: node scripts/addon-files.mjs [--check] addons/<id> [...]");
  process.exit(2);
}

function walk(dir, root = dir) {
  return readdirSync(dir).flatMap((name) => {
    // Hidden files, and an Addon's own maintenance tools (`tools/`), are not part of it.
    if (name.startsWith(".") || (dir === root && name === "tools")) return [];
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return walk(path, root);
    const rel = relative(root, path).split(sep).join("/");
    return rel === "addon.json" ? [] : [rel];
  });
}

let stale = false;
for (const dir of dirs) {
  const file = join(dir, "addon.json");
  if (!existsSync(file)) continue; // addons/schema and other non-Addon folders
  const text = readFileSync(file, "utf8");
  const manifest = JSON.parse(text);
  const files = {};
  for (const rel of walk(dir).sort()) {
    files[rel] = createHash("sha256").update(readFileSync(join(dir, rel))).digest("hex");
  }
  if (JSON.stringify(files) === JSON.stringify(manifest.files ?? {})) continue;
  if (check) {
    console.error(`${file}: files hashes are out of date; run node scripts/addon-files.mjs ${dir}`);
    stale = true;
    continue;
  }
  if (manifest.files) {
    const [major, minor, patch] = String(manifest.version).split(/[.+-]/).map(Number);
    if ([major, minor, patch].every(Number.isInteger)) manifest.version = `${major}.${minor}.${patch + 1}`;
  }
  manifest.files = files;
  writeFileSync(file, JSON.stringify(manifest, null, 2) + "\n");
  console.log(`${file}: ${Object.keys(files).length} files, version ${manifest.version}`);
}
process.exit(stale ? 1 : 0);
