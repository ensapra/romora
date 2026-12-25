// Rebuilds systems.json (Romora's console slug -> libretro-thumbnails system folder) from the
// table RomM keeps in its libretro handler. Run from the repository root:
//   node addons/libretro-thumbnails/tools/systems.mjs [RomM git ref, default master]
//   node scripts/addon-files.mjs addons/libretro-thumbnails
// Reads RomM's Python sources as text; nothing from them is run. Not part of the Addon itself.
import { writeFileSync } from "node:fs";

const ref = process.argv[2] ?? "master";
const base = `https://raw.githubusercontent.com/rommapp/romm/${ref}/backend/`;
const fetchText = async (path) => {
  const res = await fetch(base + path, { headers: { "User-Agent": "romora-addon-tools" } });
  if (!res.ok) throw new Error(`${path}: HTTP ${res.status}`);
  return res.text();
};

const [slugsPy, libretroPy] = await Promise.all([fetchText("utils/platform_slugs.py"), fetchText("handler/metadata/libretro_handler.py")]);
const slugByEnum = new Map();
for (const [, name, slug] of slugsPy.matchAll(/^\s{4}(\w+) = "([^"]+)"$/gm)) slugByEnum.set(name, slug);
if (slugByEnum.size < 100) throw new Error("platform_slugs.py looks different than expected");

// `UPS.ENUM: "Libretro - System",`
const systems = new Map();
const start = libretroPy.indexOf("LIBRETRO_PLATFORM_LIST");
for (const [, en, name] of libretroPy.slice(start).matchAll(/UPS\.(\w+):\s*"([^"]+)"/g)) {
  const slug = slugByEnum.get(en);
  if (slug && !systems.has(slug)) systems.set(slug, name);
}
// Systems libretro has box art for that RomM's table leaves out.
for (const [slug, name] of [["psvita", "Sony - PlayStation Vita"]]) if (!systems.has(slug)) systems.set(slug, name);
const sorted = Object.fromEntries([...systems].sort(([a], [b]) => a.localeCompare(b)));
writeFileSync(new URL("../systems.json", import.meta.url), JSON.stringify(sorted, null, 1) + "\n");
console.log(`${systems.size} libretro systems`);
