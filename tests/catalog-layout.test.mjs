// Checks where catalog files live, without the network: each port sits in the folder of its first
// game's console (RomM platform slug, e.g. catalog/ports/n64/), emulators stay flat, and every file
// name matches its id. Run with `npm run test:contract`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname } from "node:path";
import { parse } from "smol-toml";
import { EMULATORS, PORTS, consoleOf, manifests, portPath } from "../scripts/lib/catalog.mjs";

// RomM's own platform slugs: the PLATFORMS table that scripts/sync-platforms.mjs generates.
const table = readFileSync("src-tauri/src/platforms/romm_data.rs", "utf8").split("pub const PLATFORMS")[1].split("];")[0];
const slugs = new Set([...table.matchAll(/\("([^"]+)",/g)].map((m) => m[1]));

test("ports sit in their console's RomM folder", () => {
  const ports = manifests(PORTS);
  assert.ok(ports.length > 0);
  for (const path of ports) {
    const m = parse(readFileSync(path, "utf8"));
    const platform = consoleOf(m);
    assert.ok(platform, `${path}: needs a [[games]] entry with a platform`);
    assert.ok(slugs.has(platform), `${path}: ${platform} is not a RomM platform slug`);
    assert.equal(path, portPath(m.id, platform), `${path}: move to ${portPath(m.id, platform)}`);
  }
});

test("emulators stay flat and match their ids", () => {
  for (const path of manifests(EMULATORS)) {
    const m = parse(readFileSync(path, "utf8"));
    assert.equal(dirname(path), EMULATORS, `${path}: emulators are not sorted into folders`);
    assert.ok(path.endsWith(`${m.id}.toml`), `${path}: file name must be ${m.id}.toml`);
  }
});
