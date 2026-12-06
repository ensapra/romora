// Builds the catalog bundle the app downloads on launch, so new ports and emulators reach
// players without a reinstall. See docs/catalog-updates.md.
//
//   node scripts/catalog-bundle.mjs build <out.json>
//     Every catalog file as text, plus `generated`: the commit time (Unix seconds) of the
//     last commit that touched catalog/, so the same catalog always gives the same bytes.
//   node scripts/catalog-bundle.mjs wrap <bundle.json> <bundle.json.sig> <out.signed.json>
//     The published file: the bundle exactly as signed, with its minisign signature
//     (`tauri signer sign` output), so both arrive in one download and can't mismatch.
//   node scripts/catalog-bundle.mjs same <bundle.json> <published.signed.json>
//     Exits 0 when the published file already holds this bundle.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { EMULATORS, PORTS, manifests } from "./lib/catalog.mjs";

/** Bump only for changes old apps can't read; they then keep their own catalog. */
export const SCHEMA = 1;

const [mode, ...args] = process.argv.slice(2);
if (mode === "build") build(args[0]);
else if (mode === "wrap") wrap(...args);
else if (mode === "same") process.exit(same(...args) ? 0 : 1);
else {
  console.error("usage: catalog-bundle.mjs build <out> | wrap <bundle> <sig> <out> | same <bundle> <published>");
  process.exit(2);
}

function build(out) {
  const generated = Number(execFileSync("git", ["log", "-1", "--format=%ct", "--", "catalog"], { encoding: "utf8" }).trim());
  if (!Number.isInteger(generated) || generated <= 0) throw new Error("no commit touches catalog/ (shallow clone?)");
  const entries = [PORTS, EMULATORS].flatMap(manifests).map((path) => readFileSync(path, "utf8"));
  writeFileSync(out, JSON.stringify({ schema: SCHEMA, generated, entries }));
  console.log(`Bundled ${entries.length} catalog entries from ${new Date(generated * 1000).toISOString()}.`);
}

function wrap(bundle, sig, out) {
  const catalog = readFileSync(bundle, "utf8");
  const signature = readFileSync(sig, "utf8").trim();
  writeFileSync(out, JSON.stringify({ signature, catalog }));
}

function same(bundle, published) {
  if (!existsSync(published)) return false;
  try {
    return JSON.parse(readFileSync(published, "utf8")).catalog === readFileSync(bundle, "utf8");
  } catch {
    return false;
  }
}
