// Lists emulators that other well-kept indexes carry and catalog/emulators doesn't, so a person
// can add the ones worth having. It drafts nothing: an emulator entry needs launch arguments,
// BIOS places and setup that only a person can check.
//
// Sources:
// - Scoop's emulators bucket (https://github.com/borger/scoop-emulators, MIT License): Windows
//   emulators, kept current by its autoupdate checks.
// - Obtainium Emulation Pack (https://github.com/RJNY/Obtainium-Emulation-Pack, public domain):
//   Android emulators, with their app ids.
//
// Usage: node scripts/discover-emulators.mjs [--markdown report.md]
// Set GITHUB_TOKEN to avoid the 60 requests/hour anonymous limit.
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parse } from "smol-toml";

const EMULATORS = "catalog/emulators";
const SCOOP = "borger/scoop-emulators";
const OBTAINIUM = "https://raw.githubusercontent.com/RJNY/Obtainium-Emulation-Pack/main/obtainium-emulation-pack-latest.json";
/** Scoop manifests that are other builds of one emulator, or not emulators. */
const SCOOP_SKIP = /(-dev|-nightly|-preview|-canary|-beta|system-software|rom-manager|^mednaffe)$/;

const token = process.env.GITHUB_TOKEN || process.env.GH_TOKEN;
const headers = { "User-Agent": "romora-emulator-discovery" };
const ghHeaders = { ...headers, Accept: "application/vnd.github+json", ...(token ? { Authorization: `Bearer ${token}` } : {}) };

const norm = (s) => String(s ?? "").toLowerCase().replace(/[^a-z0-9]+/g, "");

/** `owner/repo` (with its host when not GitHub) of the first project link in `text`. */
export function repoIn(text) {
  const s = String(text ?? "");
  const gh = s.match(/(?:github\.com\/(?:repos\/)?|api\.github\.com\/repos\/)([\w.-]+\/[\w.-]+)/i);
  if (gh) return gh[1].replace(/\.git$/, "").toLowerCase();
  const forge = s.match(/https:\/\/([\w.-]+)\/(?:api\/v1\/repos\/)?([\w.-]+\/[\w.-]+)\/releases/i);
  return forge ? `${forge[1]}/${forge[2]}`.toLowerCase() : null;
}

/** Names, ids and repos the catalog already has, all normalised. */
function known() {
  const names = new Set();
  const repos = new Set();
  for (const file of readdirSync(EMULATORS).filter((f) => f.endsWith(".toml"))) {
    const m = parse(readFileSync(join(EMULATORS, file), "utf8"));
    for (const n of [m.id, m.name, ...(m.aliases ?? [])]) names.add(norm(n));
    const repo = m.source.github.toLowerCase();
    repos.add(m.source.forge ? `${m.source.forge}/${repo}` : repo);
    for (const b of m.builds ?? []) {
      if (b.github) repos.add(b.github.toLowerCase());
      if (b.android?.package) names.add(norm(b.android.package));
    }
  }
  return { names, repos };
}

async function fromScoop() {
  const r = await fetch(`https://api.github.com/repos/${SCOOP}/contents/bucket`, { headers: ghHeaders });
  if (!r.ok) throw new Error(`GitHub answered ${r.status} for the Scoop bucket`);
  const files = (await r.json()).filter((f) => f.name.endsWith(".json") && !SCOOP_SKIP.test(f.name.slice(0, -5)));
  const out = [];
  for (const f of files) {
    const m = await (await fetch(f.download_url, { headers })).json();
    const text = JSON.stringify([m.checkver, m.architecture, m.url, m.homepage]);
    out.push({
      id: f.name.slice(0, -5),
      name: f.name.slice(0, -5),
      description: m.description ?? "",
      homepage: m.homepage ?? "",
      repo: repoIn(text),
      license: typeof m.license === "string" ? m.license : m.license?.identifier ?? "",
      platform: "Windows",
      source: "Scoop emulators",
    });
  }
  return out;
}

async function fromObtainium() {
  const r = await fetch(OBTAINIUM, { headers });
  if (!r.ok) throw new Error(`Obtainium Emulation Pack answered ${r.status}`);
  return ((await r.json()).apps ?? [])
    .filter((a) => (a.categories ?? []).includes("Emulator"))
    .map((a) => {
      let about = "";
      try {
        about = JSON.parse(a.additionalSettings ?? "{}").about ?? "";
      } catch {}
      return {
        id: a.id,
        name: a.name,
        description: about,
        homepage: a.url,
        repo: repoIn(a.url),
        license: "",
        platform: "Android",
        source: "Obtainium Emulation Pack",
      };
    });
}

const { names, repos } = known();
const found = [];
for (const [label, get] of [["Scoop emulators", fromScoop], ["Obtainium Emulation Pack", fromObtainium]]) {
  try {
    found.push(...(await get()));
  } catch (err) {
    console.log(`${label} is unavailable, going on without it: ${err.message}`);
  }
}
const missing = found.filter((e) => !(e.repo && repos.has(e.repo)) && !names.has(norm(e.name)) && !names.has(norm(e.id)));
// One row per project: the same emulator often appears in both sources.
const rows = new Map();
for (const e of missing) {
  const key = e.repo ?? norm(e.name);
  const row = rows.get(key);
  if (row) row.platforms.add(e.platform);
  else rows.set(key, { ...e, platforms: new Set([e.platform]) });
}
const list = [...rows.values()].sort((a, b) => a.name.localeCompare(b.name));
for (const e of list) console.log(`${e.name.padEnd(28)} ${[...e.platforms].join("+").padEnd(16)} ${e.repo ?? e.homepage}`);
console.log(`\n${list.length} emulators the catalog doesn't have.`);

const md = process.argv.indexOf("--markdown");
if (md > 0) {
  const cell = (s) => String(s ?? "").replace(/\|/g, "\\|").replace(/\n/g, " ");
  const link = (e) => (e.repo ? `[${e.repo}](https://${e.repo.includes(".") && e.repo.split("/").length > 2 ? e.repo : `github.com/${e.repo}`})` : e.homepage);
  writeFileSync(
    process.argv[md + 1],
    [
      `${list.length} emulators listed by [Scoop's emulators bucket](https://github.com/${SCOOP}) or the [Obtainium Emulation Pack](https://github.com/RJNY/Obtainium-Emulation-Pack) are not in \`catalog/emulators\` yet.`,
      "",
      "| Emulator | Listed for | Project | What it is |",
      "| --- | --- | --- | --- |",
      ...list.map((e) => `| ${cell(e.name)} | ${[...e.platforms].join(", ")} | ${link(e)} | ${cell(e.description).slice(0, 120)} |`),
      "",
      "Add the ones worth having as `catalog/emulators/<id>.toml` (see an existing entry). Projects without GitHub or Forgejo releases can't be added yet. This list is refreshed every Monday.",
    ].join("\n") + "\n",
  );
}
