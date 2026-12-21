// Checks a built APK holds every Kotlin class in src-tauri/android/. Rust and Tauri find them by
// name at run time, so a class that R8 dropped or that never got compiled in only fails on a
// player's phone (0.1.37-beta.1: "ClassNotFoundException: dev.romora.app.RomShare").
// Usage: node scripts/android-check-apk.mjs <app.apk> [more Kotlin folders]
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const apk = process.argv[2];
if (!apk) {
  console.error("Usage: node scripts/android-check-apk.mjs <app.apk>");
  process.exit(2);
}

const listing = execFileSync("unzip", ["-Z1", apk], { encoding: "utf8" });
const dexNames = listing.split("\n").filter((n) => /^classes\d*\.dex$/.test(n));
const inApk = new Set();
for (const name of dexNames) {
  for (const cls of dexClasses(execFileSync("unzip", ["-p", apk, name], { maxBuffer: 1 << 30 }))) inApk.add(cls);
}

for (const name of ["ApkSavePatch", "PatchedApps"]) {
  if (!inApk.has(`Ldev/romora/app/${name};`)) throw new Error(`Missing APK patcher class: ${name}`);
}
if (!listing.split("\n").includes("assets/romora-save-provider.dex")) throw new Error("Missing injected save-provider dex asset");

const sources = [join("src-tauri", "android"), ...process.argv.slice(3)];
const missing = [];
let expected = 0;
for (const [source, file] of sources.flatMap((s) => readdirSync(s).filter((f) => f.endsWith(".kt")).map((f) => [s, f]))) {
  const text = readFileSync(join(source, file), "utf8");
  const pkg = text.match(/^package\s+([\w.]+)/m)?.[1];
  for (const [, name] of text.matchAll(/^(?:[a-z]+\s+)*(?:class|object)\s+(\w+)/gm)) {
    expected++;
    const descriptor = `L${pkg.replaceAll(".", "/")}/${name};`;
    if (!inApk.has(descriptor)) missing.push(`${descriptor} (${file})`);
  }
}
if (missing.length) {
  console.error(`The APK lacks ${missing.length} of Romora's Kotlin classes:\n  ${missing.join("\n  ")}`);
  process.exit(1);
}
console.log(`All ${expected} Romora Kotlin classes are in the APK (${dexNames.length} dex files).`);

/** Class descriptors defined in one dex file (header: string_ids, type_ids, class_defs). */
function dexClasses(dex) {
  const u32 = (o) => dex.readUInt32LE(o);
  const [stringsAt, typesAt, classCount, classesAt] = [u32(60), u32(68), u32(96), u32(100)];
  const string = (i) => {
    let o = u32(stringsAt + 4 * i);
    while (dex[o] & 0x80) o++; // skip the ULEB128 length
    o++;
    return dex.toString("utf8", o, dex.indexOf(0, o));
  };
  const out = [];
  for (let i = 0; i < classCount; i++) out.push(string(u32(typesAt + 4 * u32(classesAt + 32 * i))));
  return out;
}
