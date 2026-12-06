// Finds ports (recomps, decomp ports, game-specific runtimes) that are not in catalog/ports yet
// and drafts a catalog entry for each one that has a Windows, Linux or Android download in its latest
// GitHub release. It also updates the ports the catalog already has: a missing description, and
// builds for systems a project now supports (Windows, Linux, macOS) but the entry doesn't list.
//
// Sources:
// - RecompHaven (https://recomphaven.com, see lib/recomphaven.mjs), MIT License. Only projects
//   it lists as released or in beta and rates Playable or better are drafted.
// - The "Recompiled games list" (https://github.com/wangxiaoxiang5599/recompiled-games-list,
//   CC BY 4.0), which checks every project daily. Only entries marked Working are used.
// - "Awesome Switch Recomp" (https://github.com/AIshihzong/awesome-switch-recomp, CC0 1.0, see
//   lib/awesome-switch-recomp.mjs), for Switch and Switch 2 games. Only Playable projects are used.
// - GitHub topics (n64recomp, xenonrecomp, …), listed in the report for a person to look at,
//   since they say nothing about which game a repo ports.
//
// Usage: node scripts/discover-ports.mjs [--write] [--markdown report.md] [--ignore-file f]
//   --write        writes the drafts to catalog/ports/<console>/ (otherwise prints them)
//   --markdown     writes a pull request body
//   --ignore-file  extra `owner/repo` lines to skip (e.g. from closed, unmerged pull requests)
// Set GITHUB_TOKEN to avoid the 60 requests/hour anonymous limit.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { basename, dirname } from "node:path";
import { parse } from "smol-toml";
import { release } from "./lib/github-releases.mjs";
import * as haven from "./lib/recomphaven.mjs";
import * as awesomeSwitch from "./lib/awesome-switch-recomp.mjs";
import { EMULATORS, PORTS, manifests, portPath } from "./lib/catalog.mjs";

const LIST_URL = "https://raw.githubusercontent.com/wangxiaoxiang5599/recompiled-games-list/main/data/recompiled-games.json";
const TOPICS = ["n64recomp", "xenonrecomp", "rexglue", "static-recompilation", "recompilation", "decompilation"];
const IGNORE = "catalog/discovery-ignore.txt";
/** Drafts per pull request, so each one stays reviewable; the rest follow once it's merged. */
const MAX_DRAFTS = Number(process.env.MAX_DRAFTS || 20);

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

/** Every catalog file, parsed. */
function catalog() {
  const out = [];
  for (const dir of [PORTS, EMULATORS]) {
    for (const path of manifests(dir)) {
      const text = readFileSync(path, "utf8");
      out.push({ path, text, port: dir === PORTS, m: parse(text) });
    }
  }
  return out;
}

/** Repos the catalog already has, in lowercase `owner/repo`. */
function known(entries) {
  const repos = new Set();
  for (const { m } of entries) {
    repos.add(m.source.github.toLowerCase());
    for (const b of m.builds ?? []) if (b.github) repos.add(b.github.toLowerCase());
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
    if (!/(win|linux|appimage|mac|osx|darwin|universal|arm64|x64|intel)/i.test(tail)) continue;
    const p = `${escape(tail)}$`;
    if (unique(p)) return p;
  }
  const general = `^${escape(name).replace(/\d+/g, "\\d+")}$`;
  return unique(general) ? general : `^${escape(name)}$`;
}

const SKIP_ASSET = /(debug|symbols|pdb|source|src|sha256|\.sig$|\.txt$|\.json$|\.md$)/i;
const ARCHIVE = /\.(zip|7z|tar\.gz|tar\.xz|appimage|exe|msi|dmg|apk)$/i;
const MAC = /(mac|osx|darwin)/i;
const ARM = /(arm64|aarch64|apple[-_ ]?silicon|\bm1\b|[-_.]arm[-_.])/i;
const INTEL = /(x86_64|x64|amd64|intel)/i;

/** The download for a platform among a release's assets, or null. */
export function pickAsset(names, platform) {
  const usable = names.filter((n) => ARCHIVE.test(n) && !SKIP_ASSET.test(n));
  const notMac = (n) => !MAC.test(n) && !/\.dmg$/i.test(n);
  const mac = (n) => MAC.test(n) || /\.dmg$/i.test(n);
  const tests = {
    "windows-x86_64": (n) => notMac(n) && /(win|windows|x64-windows)/i.test(n) && !/(arm64|aarch64|x86(?!_64)|win32|darwin)/i.test(n),
    "linux-x86_64": (n) =>
      notMac(n) && (/linux|appimage/i.test(n) || /\.appimage$/i.test(n)) && !/(arm64|aarch64|armhf|flatpak)/i.test(n),
    // One file for both Macs: named universal, or naming no processor at all.
    macos: (n) => mac(n) && !/\.(exe|msi|appimage)$/i.test(n) && (/universal/i.test(n) || (!ARM.test(n) && !INTEL.test(n))),
    "macos-aarch64": (n) => mac(n) && ARM.test(n) && !/universal/i.test(n),
    "macos-x86_64": (n) => mac(n) && INTEL.test(n) && !/universal/i.test(n),
    // Phones run arm64: a universal APK or an arm64 one, never an x86-only build.
    android: (n) => /\.apk$/i.test(n) && !/(x86|armeabi|armv7)(?!.*(arm64|aarch64|universal))/i.test(n),
  };
  // Only Android takes an APK.
  const hits = usable.filter((n) => (platform === "android") === /\.apk$/i.test(n)).filter(tests[platform]);
  if (hits.length <= 1) return hits[0] ?? null;
  // Prefer zips and AppImages over installers and disk images, then the shortest (plainest) name.
  const rank = (n) => (/\.(zip|appimage)$/i.test(n) ? 0 : /\.(7z|tar\.\w+)$/i.test(n) ? 1 : 2);
  return hits.sort((a, b) => rank(a) - rank(b) || a.length - b.length)[0];
}

/** Builds for every system a release has a file for: Windows, Linux, macOS (one universal file, or one per processor) and Android. */
export function buildsFor(names, wanted = ["windows-x86_64", "linux-x86_64", "macos", "android"]) {
  const builds = [];
  for (const p of wanted) {
    if (p !== "macos") {
      const asset = pickAsset(names, p);
      if (asset) builds.push([p, patternFor(asset, names)]);
      continue;
    }
    const universal = pickAsset(names, "macos");
    const perCpu = ["macos-aarch64", "macos-x86_64"].map((q) => [q, pickAsset(names, q)]).filter(([, a]) => a);
    if (universal) builds.push(["macos", patternFor(universal, names)]);
    else for (const [q, a] of perCpu) builds.push([q, patternFor(a, names)]);
  }
  return builds;
}

const idFor = (repo) => repo.split("/")[1].toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
const tomlString = (s) => JSON.stringify(s);
const buildBlock = ([platform, asset]) => `[[builds]]\nplatform = ${tomlString(platform)}\nasset = '${asset}'\n`;

function draft(entry, repo, info, release, builds) {
  const lines = [
    "# Proposed by port discovery. Check the game title, console and `requires`",
    "# against the project's README before merging, then delete these two lines.",
    `id = ${tomlString(entry.id)}`,
    `name = ${tomlString(entry.name)}`,
    'kind = "port"',
    `added = ${tomlString(new Date().toISOString().slice(0, 10))}`,
    `method = ${tomlString(entry.method)}`,
  ];
  const description = entry.description || info.description?.trim().slice(0, 200);
  if (description) lines.push(`description = ${tomlString(description)}`);
  if (entry.tier) lines.push(`tier = ${tomlString(entry.tier)}`);
  lines.push(`homepage = ${tomlString(`https://github.com/${repo}`)}`);
  if (info.license?.spdx_id && info.license.spdx_id !== "NOASSERTION") lines.push(`license = ${tomlString(info.license.spdx_id)}`);
  lines.push(`requires = ${tomlString(entry.requires)}`, "", "[source]", `github = ${tomlString(repo)}`);
  if (release.prerelease) lines.push("prerelease = true");
  lines.push("", "[[games]]", `platform = ${tomlString(entry.platform)}`, `title = ${tomlString(entry.game)}`);
  for (const b of builds) lines.push("", buildBlock(b).trimEnd());
  if (builds.some(([p]) => p === "android")) {
    lines.push(
      "",
      "# TODO before merging: the app id (and the activity, if it takes the game file) that starts it, from its README,",
      "# or delete the android build. Without this table Romora can install it but not start it.",
      "# [builds.android]",
      '# package = "com.example.app"',
    );
  }
  return lines.join("\n") + "\n";
}

/** `text` with a top-level `key = value` set: replaced where it is, else added after the first of `after` it has. */
export function withField(text, key, value, after = ["method", "kind", "name"]) {
  const lines = text.split("\n");
  const line = `${key} = ${tomlString(value)}`;
  // Top-level keys come before the first table header.
  const end = lines.findIndex((l) => /^\[/.test(l.trim()));
  const top = end < 0 ? lines.length : end;
  const has = lines.findIndex((l, i) => i < top && l.startsWith(`${key} =`));
  if (has >= 0) lines[has] = line;
  else {
    const at = after.map((k) => lines.findIndex((l, i) => i < top && l.startsWith(`${k} =`))).find((i) => i >= 0) ?? -1;
    lines.splice(at + 1, 0, line);
  }
  return lines.join("\n");
}

/** `text` with build tables added right after its last `[[builds]]` table (or at the end). */
export function withBuilds(text, builds) {
  const lines = text.replace(/\n*$/, "").split("\n");
  const block = builds.map(buildBlock).join("\n").trimEnd().split("\n");
  let at = lines.length;
  const last = lines.findLastIndex((l) => l.trim() === "[[builds]]");
  const next = last < 0 ? -1 : lines.findIndex((l, i) => i > last && /^\[/.test(l.trim()));
  if (next >= 0) {
    // Comments and blank lines in front of the next table belong to that table.
    at = next;
    while (at - 1 > last && (lines[at - 1].trim() === "" || lines[at - 1].trim().startsWith("#"))) at--;
  }
  lines.splice(at, 0, "", ...block, ...(at < lines.length ? [""] : []));
  return lines.join("\n").replace(/\n{3,}/g, "\n\n") + "\n";
}

async function latestRelease(repo) {
  const latest = await github(`repos/${repo}/releases/latest`);
  if (latest) return latest;
  const all = await github(`repos/${repo}/releases?per_page=5`);
  return all?.find((r) => !r.draft) ?? null;
}

/** Candidates from the Recompiled games list. */
async function fromList() {
  const listed = await (await fetch(LIST_URL, { headers: { "User-Agent": headers["User-Agent"] } })).json();
  const out = [];
  for (const e of Array.isArray(listed) ? listed.filter((e) => e && typeof e === "object") : []) {
    const m = String(e.url ?? "").match(/^https:\/\/github\.com\/([^/]+\/[^/#?]+)/);
    if (!m || e.stage !== "Working") continue;
    const platform = CONSOLES[e.console];
    const method = METHODS[e.method];
    if (!platform || !method) continue;
    if (!(e.platforms ?? []).some((p) => p === "Windows" || p === "Linux" || p === "Android")) continue;
    if (UNWANTED.some((re) => re.test(e.note ?? ""))) continue;
    out.push({
      repo: m[1].replace(/\.git$/, ""),
      platform,
      method,
      game: e.game,
      project: e.project,
      requires: `Your own copy of ${e.game} (${e.console})`,
      source: "Recompiled games list",
    });
  }
  return out;
}

/**
 * Updates for ports the catalog already has, from what RecompHaven knows about them: a missing
 * description, and builds for systems the project now supports that the entry lacks.
 */
async function updates(entries, byRepo) {
  const changed = [];
  const flagged = [];
  for (const entry of entries.filter((x) => x.port)) {
    const { m } = entry;
    const e = byRepo.get(m.source.github.toLowerCase());
    if (!e) continue;
    for (const why of haven.concerns(e)) flagged.push({ id: m.id, repo: m.source.github, why });
    let text = entry.text;
    const what = [];
    const description = haven.summary(e.summary);
    if (!m.description && description) {
      text = withField(text, "description", description);
      what.push("description");
    }
    if (haven.TIERS.includes(e.quality) && m.tier !== e.quality) {
      text = withField(text, "tier", e.quality, ["description", "method", "kind", "name"]);
      what.push(m.tier ? `tier ${m.tier} → ${e.quality}` : `tier ${e.quality}`);
    }
    // Only systems no build covers yet, and only builds from the entry's own repository.
    const have = new Set((m.builds ?? []).map((b) => b.platform));
    const missing = (e.platforms ?? []).filter((p) => haven.RUNS_ON[p] && !haven.RUNS_ON[p].some((q) => have.has(q)));
    const wanted = missing.map((p) => haven.RUNS_ON[p][0]);
    if (wanted.length) {
      try {
        const rel = await release(m.source.github, !!m.source.prerelease, m.source.forge);
        const builds = buildsFor(rel.assets.map((a) => a.name), wanted);
        if (builds.length) {
          text = withBuilds(text, builds);
          what.push(`${builds.map(([p]) => p).join(", ")} ${builds.length === 1 ? "build" : "builds"} (${rel.tag_name})`);
        }
      } catch (err) {
        console.log(`could not update ${m.id}: ${err.message}`);
      }
    }
    if (what.length) changed.push({ id: m.id, path: entry.path, repo: m.source.github, what, text });
  }
  return { changed, flagged };
}

async function main() {
  const entries = catalog();
  const skip = new Set([...known(entries), ...lines(IGNORE), ...lines(arg("--ignore-file"))]);

  let havenProjects = [];
  try {
    havenProjects = await haven.fetchRecompHaven();
  } catch (err) {
    console.log(`RecompHaven is unavailable, going on without it: ${err.message}`);
  }
  const byRepo = new Map();
  for (const e of havenProjects) {
    const repo = haven.githubRepo(e.repo);
    if (repo && !byRepo.has(repo.toLowerCase())) byRepo.set(repo.toLowerCase(), e);
  }

  // RecompHaven first: its entries are checked by hand and carry better descriptions.
  const candidates = [];
  const seen = new Set();
  for (const c of [...havenProjects.map(haven.candidate).filter(Boolean).sort(haven.byQuality), ...(await fromList().catch((err) => {
    console.log(`The Recompiled games list is unavailable, going on without it: ${err.message}`);
    return [];
  })), ...(await awesomeSwitch.candidates({ "User-Agent": headers["User-Agent"] }).catch((err) => {
    console.log(`Awesome Switch Recomp is unavailable, going on without it: ${err.message}`);
    return [];
  }))]) {
    const key = c.repo.toLowerCase();
    if (skip.has(key) || seen.has(key)) continue;
    seen.add(key);
    candidates.push(c);
  }

  const drafted = [];
  const noBuild = [];
  const ids = new Set(manifests(PORTS).map((p) => basename(p, ".toml")));
  let tried = 0;
  for (const c of candidates) {
    if (drafted.length >= MAX_DRAFTS) break;
    tried++;
    try {
      const info = await github(`repos/${c.repo}`);
      if (!info || info.archived) continue;
      const real = info.full_name;
      if (skip.has(real.toLowerCase())) continue;
      const rel = await latestRelease(real);
      if (!rel) {
        noBuild.push({ repo: real, game: c.game, why: "no releases" });
        continue;
      }
      const builds = buildsFor(rel.assets.map((a) => a.name));
      if (!builds.some(([p]) => !p.startsWith("macos"))) {
        noBuild.push({ repo: real, game: c.game, why: `no Windows, Linux or Android file in ${rel.tag_name}` });
        continue;
      }
      let id = idFor(real);
      while (ids.has(id)) id += "-port";
      ids.add(id);
      const entry = { id, name: c.project || info.name, method: c.method, platform: c.platform, game: c.game, requires: c.requires, description: c.description, tier: c.quality };
      const text = draft(entry, real, info, rel, builds);
      drafted.push({ ...entry, repo: real, tag: rel.tag_name, platforms: builds.map(([p]) => p), source: c.source, text });
    } catch (err) {
      noBuild.push({ repo: c.repo, game: c.game, why: err.message });
    }
  }

  const { changed, flagged } = await updates(entries, byRepo);

  // Topic search: repos with releases that the lists do not know yet.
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
    for (const d of drafted) {
      const path = portPath(d.id, d.platform);
      mkdirSync(dirname(path), { recursive: true });
      writeFileSync(path, d.text);
    }
    for (const u of changed) writeFileSync(u.path, u.text);
  } else {
    for (const d of drafted) console.log(`----- ${portPath(d.id, d.platform)} (${d.repo} ${d.tag}, from ${d.source})\n${d.text}`);
    for (const u of changed) console.log(`----- ${u.path} (updated: ${u.what.join("; ")})\n${u.text}`);
  }
  console.log(
    `${drafted.length} new ports drafted, ${changed.length} updated, ${flagged.length} flagged, ${noBuild.length} skipped, ${others.length} other repos by topic`,
  );
  for (const f of flagged) console.log(`flagged ${f.id} (${f.repo}): ${f.why}`);
  for (const n of noBuild) console.log(`skipped ${n.repo} (${n.game}): ${n.why}`);

  const md = arg("--markdown");
  if (md) {
    const body = [];
    if (drafted.length) {
      body.push(
        `Port discovery found ${drafted.length} ${drafted.length === 1 ? "port" : "ports"} with downloads that the catalog does not have yet.`,
        "",
        "| Port | Game | How | Builds | Latest | Found on |",
        "| --- | --- | --- | --- | --- | --- |",
        ...drafted.map(
          (d) => `| [${d.name}](https://github.com/${d.repo}) | ${d.game} (${d.platform}) | ${d.method} | ${d.platforms.join(", ")} | ${d.tag} | ${d.source} |`,
        ),
        "",
        "Each file was drafted automatically: check the game title, console and `requires` against the project's README, and remove the two comment lines at the top. Every draft points at the project's own GitHub releases; none of them hosts game data. Once merged, the VirusTotal check scans each new file before the app offers it.",
        "",
        "To turn a port down, delete its file from this branch and add its `owner/repo` to `catalog/discovery-ignore.txt`. Closing this pull request without merging turns down all of them.",
      );
      const left = candidates.length - tried;
      if (left) body.push("", `${left} more ${left === 1 ? "project waits" : "projects wait"} to be checked; they follow once this is merged.`);
    }
    if (changed.length) {
      body.push("", `### Updates to ${changed.length} ${changed.length === 1 ? "port" : "ports"} already in the catalog`, "");
      for (const u of changed) body.push(`- \`${u.id}\` ([${u.repo}](https://github.com/${u.repo})): ${u.what.join("; ")}`);
    }
    if (flagged.length) {
      body.push("", "### Ports to look at", "");
      for (const f of flagged) body.push(`- \`${f.id}\` ([${f.repo}](https://github.com/${f.repo})): ${f.why}`);
    }
    if (others.length) {
      body.push("", "<details><summary>Other repos tagged with recompilation topics, not drafted</summary>", "");
      for (const o of others.slice(0, 40)) body.push(`- [${o.repo}](https://github.com/${o.repo}) ★${o.stars} ${o.description.replace(/\|/g, "\\|").slice(0, 120)}`);
      body.push("", "</details>");
    }
    body.push(
      "",
      `<!-- discovered: ${drafted.map((d) => d.repo).join(",")} -->`,
      "",
      "Sources: [RecompHaven](https://recomphaven.com) (MIT), [Recompiled games list](https://github.com/wangxiaoxiang5599/recompiled-games-list) (CC BY 4.0) and GitHub topics.",
    );
    writeFileSync(md, body.join("\n").replace(/^\n+/, "") + "\n");
  }
}

if (import.meta.url === `file://${process.argv[1]}`) {
  main().catch((e) => {
    console.error(e);
    process.exit(1);
  });
}
