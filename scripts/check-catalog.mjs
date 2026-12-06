// Checks every catalog entry (ports and emulators) against GitHub (or its `source.forge` server): the repo exists, it has a release, and each
// build's `asset` pattern matches exactly one file of that release. With --apks it also downloads
// every Android build and checks that the app id inside the APK is the catalog's `package`
// (needs aapt2 from the Android SDK build-tools, found through ANDROID_HOME).
// Usage: node scripts/check-catalog.mjs [--apks] [--markdown report.md]
// Set GITHUB_TOKEN to avoid the 60 requests/hour anonymous limit.
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join } from "node:path";
import { parse } from "smol-toml";
import { release } from "./lib/github-releases.mjs";
import { EMULATORS, PORTS, consoleOf, manifests, portPath } from "./lib/catalog.mjs";

const dirs = [PORTS, EMULATORS];
const checkApks = process.argv.includes("--apks");
const aapt2 = checkApks ? findAapt2() : null;
if (checkApks && !aapt2) {
  console.error("--apks needs aapt2: set ANDROID_HOME to an Android SDK with build-tools.");
  process.exit(2);
}
const apkDir = checkApks ? mkdtempSync(join(tmpdir(), "romora-apks-")) : null;
const rows = [];
let failures = 0;
for (const dir of dirs) {
  for (const path of manifests(dir)) {
    const file = basename(path);
    let m;
    try {
      m = parse(readFileSync(path, "utf8"));
    } catch (e) {
      rows.push({ id: file, platform: "-", status: "FAIL", detail: `invalid TOML: ${e.message}` });
      failures++;
      continue;
    }
    if (`${m.id}.toml` !== file) {
      rows.push({ id: m.id, platform: "-", status: "FAIL", detail: `file name must be ${m.id}.toml` });
      failures++;
    }
    if (dir === PORTS ? path !== portPath(m.id, consoleOf(m)) : dirname(path) !== dir) {
      // Ports go in their first game's console folder (RomM platform slug); emulators stay flat.
      const want = dir === PORTS ? portPath(m.id, consoleOf(m)) : join(dir, `${m.id}.toml`);
      rows.push({ id: m.id, platform: "-", status: "FAIL", detail: `move to ${want}` });
      failures++;
    }
    if (m.art) {
      // The picture on the port's Store tile, read straight from its repository.
      const url = `https://raw.githubusercontent.com/${m.source.github}/HEAD/${m.art.split("/").map(encodeURIComponent).join("/")}`;
      const r = await fetch(url, { method: "HEAD", signal: AbortSignal.timeout(15_000) }).catch(() => null);
      const type = r?.headers.get("content-type") ?? "";
      const ok = !!r?.ok && type.startsWith("image/");
      // Art is optional and the app copes without it: only a wrong path fails, not a network hiccup.
      const status = ok ? "ok" : r ? "FAIL" : "warn";
      rows.push({ id: m.id, platform: "art", status, detail: ok ? m.art : `${m.art}: ${r ? `${r.status} ${type}` : "unreachable"}` });
      if (status === "FAIL") failures++;
    }
    for (const b of m.builds ?? []) {
      const repo = b.github ?? m.source.github;
      const forge = b.github ? undefined : m.source.forge;
      try {
        const rel = await release(repo, !!m.source.prerelease, forge);
        const re = new RegExp(b.asset);
        const hits = rel.assets.filter((a) => re.test(a.name));
        if (hits.length === 1) {
          rows.push({ id: m.id, platform: b.platform, status: "ok", detail: `${rel.tag_name}: ${hits[0].name}` });
          if (checkApks && b.platform === "android") {
            const row = await checkApkPackage(m, b, hits[0]);
            rows.push(row);
            if (row.status === "FAIL") failures++;
          }
        } else {
          failures++;
          const what = hits.length
            ? `matches ${hits.length} files: ${hits.map((h) => h.name).join(", ")}`
            : `matches no file (files: ${rel.assets.map((a) => a.name).join(", ") || "none"})`;
          rows.push({ id: m.id, platform: b.platform, status: "FAIL", detail: `${rel.tag_name}: \`${b.asset}\` ${what}` });
        }
      } catch (e) {
        failures++;
        rows.push({ id: m.id, platform: b.platform, status: "FAIL", detail: e.message });
      }
    }
  }
}

if (apkDir) rmSync(apkDir, { recursive: true, force: true });

/** The Android build's `[builds.android] package` against the app id inside its APK. */
async function checkApkPackage(m, b, asset) {
  const row = (status, detail) => ({ id: m.id, platform: "android app", status, detail });
  const listed = b.android?.package;
  if (!listed) return row("FAIL", "no [builds.android] table right below the android build: Romora can't find or start the app");
  const file = join(apkDir, `${m.id}.apk`);
  try {
    const r = await fetch(asset.browser_download_url, { signal: AbortSignal.timeout(300_000) });
    if (!r.ok) return row("FAIL", `download answered ${r.status}`);
    writeFileSync(file, Buffer.from(await r.arrayBuffer()));
    const real = execFileSync(aapt2, ["dump", "packagename", file], { encoding: "utf8" }).trim();
    return real === listed ? row("ok", real) : row("FAIL", `the APK's app id is \`${real}\`, the catalog says \`${listed}\``);
  } catch (e) {
    return row("FAIL", `could not read the APK: ${e.message}`);
  } finally {
    rmSync(file, { force: true });
  }
}

/** aapt2 from the newest Android SDK build-tools, or null. */
function findAapt2() {
  const sdk = process.env.ANDROID_HOME || process.env.ANDROID_SDK_ROOT;
  const tools = sdk && join(sdk, "build-tools");
  if (!tools || !existsSync(tools)) return null;
  const versions = readdirSync(tools).sort((a, b) => b.localeCompare(a, undefined, { numeric: true }));
  const exe = process.platform === "win32" ? "aapt2.exe" : "aapt2";
  return versions.map((v) => join(tools, v, exe)).find((p) => existsSync(p)) ?? null;
}

for (const r of rows) console.log(`${r.status.padEnd(4)} ${r.id.padEnd(20)} ${r.platform.padEnd(15)} ${r.detail}`);
console.log(`\n${rows.length - failures} ok, ${failures} failing`);

const mdIndex = process.argv.indexOf("--markdown");
if (mdIndex > 0) {
  const lines = [
    `${failures} catalog ${failures === 1 ? "entry no longer matches" : "entries no longer match"} their latest GitHub release.`,
    "",
    "| Entry | Platform | Problem |",
    "| --- | --- | --- |",
    ...rows.filter((r) => r.status === "FAIL").map((r) => `| ${r.id} | ${r.platform} | ${r.detail.replace(/\|/g, "\\|")} |`),
    "",
    "Fix the `asset` pattern in the entry's file under `catalog/`, or remove the build if the project stopped publishing it. For an \"android app\" row, set `[builds.android] package` to the app id inside the APK.",
  ];
  writeFileSync(process.argv[mdIndex + 1], lines.join("\n") + "\n");
}
process.exit(failures ? 1 : 0);
