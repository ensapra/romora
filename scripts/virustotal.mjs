// Looks up the current release file of every build RecompLauncher's list names on VirusTotal
// and writes virustotal.json,
// which the app downloads to show a result in the Store and to refuse flagged files.
// See docs/virustotal.md.
//
// Usage: node scripts/virustotal.mjs --previous old.json --out virustotal.json
//
// - The SHA-256 comes from GitHub's asset `digest`; for files without one, the file is
//   downloaded here and hashed (and the app then verifies downloads against that hash).
// - Files VirusTotal has never seen are uploaded, then picked up on a later run.
// - Results are reused for RECHECK_DAYS; pending uploads are asked about every run.
// - Needs VIRUSTOTAL_API_KEY (a free key allows 4 requests a minute, 500 a day). Without it
//   the script writes nothing and exits cleanly, so the workflow is harmless until set up.
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream, existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { buildAsset, release } from "./lib/github-releases.mjs";

/** The list whose builds are scanned here (the one the RecompLauncher Addon reads). Quiver
 * checks its own files and gives their SHA-256, which the app verifies downloads against. */
const LIST = process.env.VT_LIST || "https://recomplauncher.com/pc-catalog.json";
const PLATFORMS = { windows: "windows-x86_64", linux: "linux-x86_64", macos: "macos" };

const RECHECK_DAYS = 7;
/** Stays under the free key's 500 a day, with room for a manual run. */
const MAX_CALLS = Number(process.env.VT_MAX_CALLS || 400);
/** Free keys allow 4 requests a minute. */
const GAP_MS = Number(process.env.VT_GAP_MS || 15_500);
/** VirusTotal's own upload limit. */
const MAX_UPLOAD = 650 * 1024 * 1024;
const DIRECT_UPLOAD = 32 * 1024 * 1024;
/** Overridable only for tests against a local stand-in. */
const API = process.env.VT_API || "https://www.virustotal.com/api/v3";

const arg = (name) => {
  const i = process.argv.indexOf(name);
  return i > 0 ? process.argv[i + 1] : undefined;
};
const outPath = arg("--out") ?? "virustotal.json";
const previousPath = arg("--previous");
const key = process.env.VIRUSTOTAL_API_KEY;
if (!key) {
  console.log("VIRUSTOTAL_API_KEY is not set: nothing to do.");
  process.exit(0);
}

const previous = previousPath && existsSync(previousPath) ? JSON.parse(readFileSync(previousPath, "utf8")) : {};
const files = previous.files ?? {};
const assets = previous.assets ?? {};
const now = new Date();
const daysSince = (iso) => (iso ? (now - new Date(iso)) / 86_400_000 : Infinity);

// --- VirusTotal, one request at a time, spaced for the free key's rate limit ---------------

class QuotaExceeded extends Error {}
let calls = 0;
let last = 0;
async function vt(path, init = {}) {
  if (calls >= MAX_CALLS) throw new QuotaExceeded(`reached ${MAX_CALLS} calls this run`);
  for (let attempt = 0; ; attempt++) {
    const wait = last + GAP_MS - Date.now();
    if (wait > 0) await new Promise((r) => setTimeout(r, wait));
    last = Date.now();
    calls++;
    const r = await fetch(path.startsWith("http") ? path : API + path, {
      ...init,
      headers: { "x-apikey": key, accept: "application/json", ...init.headers },
    });
    if (r.status === 429) {
      const body = await r.json().catch(() => ({}));
      if (body?.error?.code === "QuotaExceededError" || attempt >= 2) throw new QuotaExceeded("VirusTotal quota used up");
      await new Promise((res) => setTimeout(res, 60_000));
      continue;
    }
    return r;
  }
}

/** The stored result for a file, or undefined when VirusTotal has never seen it. */
async function report(sha256) {
  const r = await vt(`/files/${sha256}`);
  if (r.status === 404) return undefined;
  if (!r.ok) throw new Error(`VirusTotal answered ${r.status} for ${sha256}`);
  const a = (await r.json()).data?.attributes ?? {};
  const s = a.last_analysis_stats ?? {};
  // Not analysed yet: uploaded moments ago, by us or someone else.
  if (!a.last_analysis_date) return { pending: true, checked: now.toISOString() };
  return {
    malicious: s.malicious ?? 0,
    suspicious: s.suspicious ?? 0,
    engines: (s.malicious ?? 0) + (s.suspicious ?? 0) + (s.undetected ?? 0) + (s.harmless ?? 0),
    scanned: new Date(a.last_analysis_date * 1000).toISOString(),
    checked: now.toISOString(),
  };
}

async function upload(path, size) {
  let url = "/files";
  if (size > DIRECT_UPLOAD) {
    const r = await vt("/files/upload_url");
    if (!r.ok) throw new Error(`upload_url: VirusTotal answered ${r.status}`);
    url = (await r.json()).data;
  }
  const form = new FormData();
  form.append("file", new Blob([readFileSync(path)]), "file");
  const r = await vt(url, { method: "POST", body: form });
  if (!r.ok) throw new Error(`upload: VirusTotal answered ${r.status}`);
}

// --- Release files ---------------------------------------------------------------------------

const work = join(tmpdir(), `romora-vt-${process.pid}`);

/** Downloads a release file into the work folder and returns its path and SHA-256. */
async function fetchFile(url) {
  const path = join(work, "file");
  rmSync(work, { recursive: true, force: true });
  mkdirSync(work, { recursive: true });
  const r = await fetch(url, { redirect: "follow" });
  if (!r.ok || !r.body) throw new Error(`download answered ${r.status}`);
  await pipeline(Readable.fromWeb(r.body), createWriteStream(path));
  const hash = createHash("sha256");
  await pipeline(createReadStream(path), hash);
  return { path, sha256: hash.digest("hex") };
}

/** A file-name glob as the app reads it: `*` and `?`, anchored. */
const globRegex = (glob) => new RegExp("^" + glob.replace(/[.+^${}()|[\]\\]/g, "\\$&").replaceAll("*", ".*").replaceAll("?", ".") + "$", "i");

async function catalogAssets() {
  const res = await fetch(LIST);
  if (!res.ok) throw new Error(`${LIST} answered ${res.status}`);
  const out = [];
  for (const a of (await res.json()).apps ?? []) {
    if (a.soon || !a.repo || a.host === "gitlab" || !a.assets || Array.isArray(a.assets)) continue;
    for (const [os, glob] of Object.entries(a.assets)) {
      const platform = PLATFORMS[os];
      if (!platform || typeof glob !== "string" || !glob) continue;
      out.push({ id: a.id, platform, repo: a.repo, prerelease: false, build: { platform, asset: globRegex(glob).source } });
    }
  }
  return out;
}

// --- Run -------------------------------------------------------------------------------------

const seenFiles = new Set();
const seenAssets = new Set();
/** Printed as it goes, so a long run shows its progress in the Actions log. */
const log = (line) => console.log(line);
let stopped = "";

function save() {
  // Only files the catalog still points at, so the file stays small.
  const keep = (obj, seen) => Object.fromEntries(Object.entries(obj).filter(([k]) => seen.has(k) || stopped));
  const json = { updated: now.toISOString(), files: keep(files, seenFiles), assets: keep(assets, seenAssets) };
  writeFileSync(outPath, JSON.stringify(json, null, 1) + "\n");
}

for (const b of await catalogAssets()) {
  let asset;
  try {
    const rel = await release(b.repo, b.prerelease, b.forge);
    asset = await buildAsset(rel, b.build);
  } catch (e) {
    log(`skip ${b.id} ${b.platform}: ${e.message}`);
    continue;
  }
  const url = asset.browser_download_url;
  if (seenAssets.has(url)) continue;
  seenAssets.add(url);
  try {
    let local;
    let sha256 = /^sha256:([0-9a-f]{64})$/i.exec(asset.digest ?? "")?.[1]?.toLowerCase();
    if (!sha256) {
      const known = assets[url];
      if (known && known.size === asset.size) sha256 = known.sha256;
      else {
        local = await fetchFile(url);
        sha256 = local.sha256;
        assets[url] = { sha256, size: asset.size };
      }
    } else delete assets[url];
    seenFiles.add(sha256);

    const had = files[sha256];
    if (had && !had.pending && daysSince(had.checked) < RECHECK_DAYS) {
      log(`keep ${b.id} ${b.platform}: ${had.malicious}/${had.engines}`);
      continue;
    }
    if (stopped) continue;
    const found = await report(sha256);
    if (found) {
      files[sha256] = found;
      log(`${found.pending ? "wait" : found.malicious ? "FLAG" : "ok  "} ${b.id} ${b.platform}: ${found.pending ? "analysis pending" : `${found.malicious}/${found.engines}`}`);
    } else if (asset.size > MAX_UPLOAD) {
      log(`skip ${b.id} ${b.platform}: unknown to VirusTotal and over its upload limit`);
    } else {
      local ??= await fetchFile(url);
      if (local.sha256 !== sha256) throw new Error(`downloaded file does not match its digest`);
      await upload(local.path, statSync(local.path).size);
      files[sha256] = { pending: true, checked: now.toISOString() };
      log(`sent ${b.id} ${b.platform}: uploaded to VirusTotal`);
    }
  } catch (e) {
    if (e instanceof QuotaExceeded) {
      stopped = e.message;
      log(`stop: ${e.message}; the rest waits for the next run`);
    } else log(`err  ${b.id} ${b.platform}: ${e.message}`);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
  save();
}

save();
console.log(`\n${calls} VirusTotal requests.`);
