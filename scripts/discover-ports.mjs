// Finds ports (recomps, decomp ports, game-specific runtimes) that are not in catalog/ports yet
// and drafts a catalog entry for each one that has a Windows or Linux download in its latest
// GitHub release.
//
// Sources:
// - The "Recompiled games list" (https://github.com/wangxiaoxiang5599/recompiled-games-list,
//   CC BY 4.0), which checks every project daily. Only entries marked Working are used.
// - GitHub topics (n64recomp, xenonrecomp, …), listed in the report for a person to look at,
//   since they say nothing about which game a repo ports.
//
// Usage: node scripts/discover-ports.mjs [--write] [--markdown report.md] [--ignore-file f]
//   --write        writes the drafts to catalog/ports/ (otherwise prints them)
//   --markdown     writes a pull request body
//   --ignore-file  extra `owner/repo` lines to skip (e.g. from closed, unmerged pull requests)
// Set GITHUB_TOKEN to avoid the 60 requests/hour anonymous limit.
import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { parse } from "smol-toml";

const LIST_URL = "https://raw.githubusercontent.com/wangxiaoxiang5599/recompiled-games-list/main/data/recompiled-games.json";
const TOPICS = ["n64recomp", "xenonrecomp", "rexglue", "static-recompilation", "recompilation", "decompilation"];
const PORTS = "catalog/ports";
const IGNORE = "catalog/discovery-ignore.txt";

/** Console names used by the list, as RomM platform slugs. */
const CONSOLES = {
  "N64": "n64",
  "GameCube": "ngc",
  "Wii": "wii",
  "Wii U": "wiiu",
  "Switch": "switch",
  "PS1": "psx",
  "PS2": "ps2",
  "PS3": "ps3",
  "PS4": "ps4",
  "PSP": "psp",
  "Xbox": "xbox",
  "Xbox 360": "xbox360",
  "Game Boy": "gb",
  "Game Boy Color": "gbc",
  "Game Boy Advance": "gba",
  "SNES": "snes",
  "NES": "nes",
  "Genesis": "genesis",
  "Dreamcast": "dc",
  "Saturn": "saturn",
};

const METHODS = {
  "Static recompilation": "recomp",
  "Decompilation": "decomp",
  "Game-specific runtime": "runtime",
};

/** Words in a list note that rule a project out: Romora never links game data or closed tools. */
const UNWANTED = [/closed[- ]source/i, /no source published/i, /bundles .*(texture|music)/i, /taken down/i];

const token = process.env.GITHUB_TOKEN || process.env.GH_TOKEN;
const headers = { "User-Agent": "romora-port-discovery", Accept: "application/vnd.github+json" };
if (token) headers.Authorization = `Bearer ${token}`;

const arg = (name) => {
  const i = process.argv.indexOf(name);
  return i > 0 ? process.argv[i + 1] : undefined;
};

async function github(path) {
  const r = await fetch(`https://api.github.com/${path}`, { headers });
  if (r.status === 404) return null;
  if (!r.ok) throw new Error(`GitHub answered ${r.status} for ${path}`);
  return r.json();
}

function lines(file) {
  if (!file || !existsSync(file)) return [];
  return readFileSync(file, "utf8")
    .split("\n")
    .map((l) => l.replace(/#.*/, "").trim().toLowerCase())
    .filter(Boolean);
}

/** Repos the catalog already has, in lowercase `owner/repo`. */
function known() {
  const repos = new Set();
  for (const dir of [PORTS, "catalog/emulators"]) {
    for (const f of readdirSync(dir).filter((f) => f.endsWith(".toml"))) {
      const m = parse(readFileSync(join(dir, f), "utf8"));
      repos.add(m.source.github.toLowerCase());
      for (const b of m.builds ?? []) if (b.github) repos.add(b.github.toLowerCase());
    }
  }
  return repos;
}

const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/** A pattern for `name` that survives version bumps and matches only it among `all`. */
export function patternFor(name, all) {
  const unique = (p) => {
    const re = new RegExp(p);
    return re.test(name) && all.filter((a) => re.test(a)).length === 1;
  };
  // Shortest ending, from a separator on, that names the platform and matches only this file,
  // e.g. "-Windows.zip" in "Game-v1.2.0-Windows.zip". Endings never include the version.
  const version = [...name.matchAll(/v?\d+(?:[.-]\d+)+/gi)].pop();
  const from = version ? version.index + version[0].length : 0;
  for (let i = name.length - 1; i >= from; i--) {
    if (!"-_. ".includes(name[i])) continue;
    const tail = name.slice(i);
    if (!/(win|linux|appimage)/i.test(tail)) continue;
    const p = `${escape(tail)}$`;
    if (unique(p)) return p;
  }
  const general = `^${escape(name).replace(/\d+/g, "\\d+")}$`;
  return unique(general) ? general : `^${escape(name)}$`;
}

const SKIP_ASSET = /(debug|symbols|pdb|source|src|sha256|\.sig$|\.txt$|\.json$|\.md$)/i;
const ARCHIVE = /\.(zip|7z|tar\.gz|tar\.xz|appimage|exe|msi)$/i;

/** The download for a platform among a release's assets, or null. */
export function pickAsset(names, platform) {
  const usable = names.filter((n) => ARCHIVE.test(n) && !SKIP_ASSET.test(n));
  const tests = {
    "windows-x86_64": (n) => /(win|windows|x64-windows)/i.test(n) && !/(arm64|aarch64|x86(?!_64)|win32)/i.test(n),
    "linux-x86_64": (n) =>
      (/linux|appimage/i.test(n) || /\.appimage$/i.test(n)) && !/(arm64|aarch64|armhf|flatpak)/i.test(n),
  };
  const hits = usable.filter(tests[platform]);
  if (hits.length <= 1) return hits[0] ?? null;
  // Prefer zips and AppImages over installers, then the shortest (plainest) name.
  const rank = (n) => (/\.(zip|appimage)$/i.test(n) ? 0 : /\.(7z|tar\.\w+)$/i.test(n) ? 1 : 2);
  return hits.sort((a, b) => rank(a) - rank(b) || a.length - b.length)[0];
}

const idFor = (repo) => repo.split("/")[1].toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
const tomlString = (s) => JSON.stringify(s);

function draft(entry, repo, info, release, builds) {
  const lines = [
    "# Proposed by the weekly port discovery. Check the game title, console and `requires`",
    "# against the project's README before merging, then delete these two lines.",
    `id = ${tomlString(entry.id)}`,
    `name = ${tomlString(entry.name)}`,
    'kind = "port"',
    `method = ${tomlString(entry.method)}`,
  ];
  if (info.description) lines.push(`description = ${tomlString(info.description.trim().slice(0, 200))}`);
  lines.push(`homepage = ${tomlString(`https://github.com/${repo}`)}`);
  if (info.license?.spdx_id && info.license.spdx_id !== "NOASSERTION") lines.push(`license = ${tomlString(info.license.spdx_id)}`);
  lines.push(`requires = ${tomlString(entry.requires)}`, "", "[source]", `github = ${tomlString(repo)}`);
  if (release.prerelease) lines.push("prerelease = true");
  lines.push("", "[[games]]", `platform = ${tomlString(entry.platform)}`, `title = ${tomlString(entry.game)}`);
  for (const [platform, asset] of builds) {
    lines.push("", "[[builds]]", `platform = ${tomlString(platform)}`, `asset = '${asset}'`);
  }
  return lines.join("\n") + "\n";
}

async function latestRelease(repo) {
  const latest = await github(`repos/${repo}/releases/latest`);
  if (latest) return latest;
  const all = await github(`repos/${repo}/releases?per_page=5`);
  return all?.find((r) => !r.draft) ?? null;
}

async function main() {
  const skip = new Set([...known(), ...lines(IGNORE), ...lines(arg("--ignore-file"))]);
  const listed = await (await fetch(LIST_URL, { headers: { "User-Agent": headers["User-Agent"] } })).json();
  const list = Array.isArray(listed) ? listed.filter((e) => e && typeof e === "object") : [];

  const candidates = [];
  const seen = new Set();
  for (const e of list) {
    const m = String(e.url ?? "").match(/^https:\/\/github\.com\/([^/]+\/[^/#?]+)/);
    if (!m || e.stage !== "Working") continue;
    const repo = m[1].replace(/\.git$/, "");
    const platform = CONSOLES[e.console];
    const method = METHODS[e.method];
    if (!platform || !method || skip.has(repo.toLowerCase()) || seen.has(repo.toLowerCase())) continue;
    if (!(e.platforms ?? []).some((p) => p === "Windows" || p === "Linux")) continue;
    if (UNWANTED.some((re) => re.test(e.note ?? ""))) continue;
    seen.add(repo.toLowerCase());
    candidates.push({ repo, e, platform, method });
  }

  const drafted = [];
  const noBuild = [];
  const ids = new Set(readdirSync(PORTS).map((f) => f.replace(/\.toml$/, "")));
  for (const { repo, e, platform, method } of candidates) {
    try {
      const info = await github(`repos/${repo}`);
      if (!info || info.archived) continue;
      const real = info.full_name;
      if (skip.has(real.toLowerCase())) continue;
      const release = await latestRelease(real);
      if (!release) {
        noBuild.push({ repo: real, game: e.game, why: "no releases" });
        continue;
      }
      const names = release.assets.map((a) => a.name);
      const builds = [];
      for (const p of ["windows-x86_64", "linux-x86_64"]) {
        const asset = pickAsset(names, p);
        if (asset) builds.push([p, patternFor(asset, names)]);
      }
      if (!builds.length) {
        noBuild.push({ repo: real, game: e.game, why: `no Windows or Linux file in ${release.tag_name}` });
        continue;
      }
      let id = idFor(real);
      while (ids.has(id)) id += "-port";
      ids.add(id);
      const entry = {
        id,
        name: e.project || info.name,
        method,
        platform,
        game: e.game,
        requires: `Your own copy of ${e.game} (${e.console})`,
      };
      const text = draft(entry, real, info, release, builds);
      drafted.push({ ...entry, repo: real, tag: release.tag_name, platforms: builds.map(([p]) => p), text });
    } catch (err) {
      noBuild.push({ repo, game: e.game, why: err.message });
    }
  }

  // Topic search: repos with releases that the list does not know yet.
  const others = [];
  for (const topic of TOPICS) {
    const found = await github(`search/repositories?q=${encodeURIComponent(`topic:${topic} stars:>=50 archived:false`)}&sort=stars&per_page=30`);
    for (const r of found?.items ?? []) {
      const key = r.full_name.toLowerCase();
      if (skip.has(key) || seen.has(key) || others.some((o) => o.repo === r.full_name)) continue;
      others.push({ repo: r.full_name, stars: r.stargazers_count, description: r.description ?? "" });
    }
  }

  if (process.argv.includes("--write")) {
    for (const d of drafted) writeFileSync(join(PORTS, `${d.id}.toml`), d.text);
  } else {
    for (const d of drafted) console.log(`----- ${PORTS}/${d.id}.toml (${d.repo} ${d.tag})\n${d.text}`);
  }
  console.log(`${drafted.length} new ports drafted, ${noBuild.length} skipped, ${others.length} other repos by topic`);
  for (const n of noBuild) console.log(`skipped ${n.repo} (${n.game}): ${n.why}`);

  const md = arg("--markdown");
  if (md) {
    const body = [
      `Weekly port discovery found ${drafted.length} ${drafted.length === 1 ? "port" : "ports"} with Windows or Linux downloads that the catalog does not have yet.`,
      "",
      "| Port | Game | How | Builds | Latest |",
      "| --- | --- | --- | --- | --- |",
      ...drafted.map(
        (d) => `| [${d.name}](https://github.com/${d.repo}) | ${d.game} (${d.platform}) | ${d.method} | ${d.platforms.join(", ")} | ${d.tag} |`,
      ),
      "",
      "Each file was drafted automatically: check the game title, console and `requires` against the project's README, and remove the two comment lines at the top. Every draft points at the project's own GitHub releases; none of them hosts game data.",
      "",
      "To turn a port down, delete its file from this branch and add its `owner/repo` to `catalog/discovery-ignore.txt`. Closing this pull request without merging turns down all of them.",
    ];
    if (others.length) {
      body.push("", "<details><summary>Other repos tagged with recompilation topics, not drafted</summary>", "");
      for (const o of others.slice(0, 40)) body.push(`- [${o.repo}](https://github.com/${o.repo}) ★${o.stars} ${o.description.replace(/\|/g, "\\|").slice(0, 120)}`);
      body.push("", "</details>");
    }
    body.push(
      "",
      `<!-- discovered: ${drafted.map((d) => d.repo).join(",")} -->`,
      "",
      "Sources: [Recompiled games list](https://github.com/wangxiaoxiang5599/recompiled-games-list) (CC BY 4.0) and GitHub topics.",
    );
    writeFileSync(md, body.join("\n") + "\n");
  }
}

if (import.meta.url === `file://${process.argv[1]}`) {
  main().catch((e) => {
    console.error(e);
    process.exit(1);
  });
}
