#!/usr/bin/env node
// Checks every Addon against the Addon format's JSON Schemas (addons/schema/v1/): each
// addon.json, the data files their catalogs ship, addons/defaults.json and the template in
// docs/addon-template. Usage: node scripts/check-addons.mjs [folder ...]  (default: all of them)
import Ajv2020 from "ajv/dist/2020.js";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";

const schemaDir = join("addons", "schema", "v1");
const ajv = new Ajv2020({ allErrors: true, strict: false });
for (const f of readdirSync(schemaDir).filter((f) => f.endsWith(".schema.json"))) {
  ajv.addSchema(JSON.parse(readFileSync(join(schemaDir, f), "utf8")));
}
const id = (f) => `https://raw.githubusercontent.com/ensapra/romora/main/addons/schema/v1/${f}`;
const read = (file) => JSON.parse(readFileSync(file, "utf8"));

let failed = 0;
function check(schema, file, value = read(file)) {
  const validate = ajv.getSchema(id(schema));
  if (validate(value)) return;
  failed++;
  for (const e of validate.errors.slice(0, 10)) console.error(`${file}${e.instancePath}: ${e.message}${e.params?.allowedValues ? ` (${e.params.allowedValues.join(", ")})` : ""}`);
}

const args = process.argv.slice(2);
const folders = args.length
  ? args
  : [...readdirSync("addons").map((d) => join("addons", d)), join("docs", "addon-template")].filter((d) => existsSync(join(d, "addon.json")));
for (const dir of folders) {
  const manifestFile = join(dir, "addon.json");
  const manifest = read(manifestFile);
  check("addon.schema.json", manifestFile, manifest);
  const data = manifest.catalog?.data;
  if (data) check("entries.schema.json", join(dir, data));
}
if (!args.length) {
  const defaults = join("addons", "defaults.json");
  check("defaults.schema.json", defaults);
  for (const d of read(defaults).preinstalled) {
    if (!existsSync(join("addons", d, "addon.json"))) {
      failed++;
      console.error(`${defaults}: addons/${d} has no addon.json`);
    }
  }
}
console.log(failed ? `${failed} file(s) don't follow the Addon format` : `${folders.length} Addons follow the Addon format`);
process.exit(failed ? 1 : 0);
