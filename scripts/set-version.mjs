// Sets the app version in package.json, tauri.conf.json and Cargo.toml, and Android's versionCode.
// Used by the Release workflow. Usage: node scripts/set-version.mjs 0.2.0 (or 0.2.0-beta.1)
import { readFileSync, writeFileSync } from "node:fs";
import { androidVersionCode } from "./lib/version-code.mjs";

const version = process.argv[2];
if (!/^\d+\.\d+\.\d+(-beta\.\d+)?$/.test(version ?? "")) {
  console.error("Usage: node scripts/set-version.mjs <major.minor.patch>[-beta.N]");
  process.exit(1);
}
const json = (path, edit) => {
  const data = JSON.parse(readFileSync(path, "utf8"));
  data.version = version;
  edit?.(data);
  writeFileSync(path, JSON.stringify(data, null, 2) + "\n");
};
const versionCode = androidVersionCode(version);
json("package.json");
json("src-tauri/tauri.conf.json", (conf) => {
  conf.bundle ??= {};
  conf.bundle.android = { ...conf.bundle.android, versionCode };
});
const cargo = "src-tauri/Cargo.toml";
writeFileSync(cargo, readFileSync(cargo, "utf8").replace(/^version = ".*"$/m, `version = "${version}"`));
console.log(`Version set to ${version} (Android versionCode ${versionCode})`);
