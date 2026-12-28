// Starts a throwaway RomM in Docker with a tiny library, creates a test account and scans,
// so the Rust live tests (src-tauri/src/romm_live.rs) can run against a real server.
//
//   node tests/romm/seed.mjs          start, seed, print the env vars the tests read
//   node tests/romm/seed.mjs --down   stop and delete everything
//
// The ROMs are made-up bytes, not real games: RomM only needs a file in roms/<platform>/.
import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync, rmSync, appendFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { join } from "node:path";

const here = fileURLToPath(new URL(".", import.meta.url));
const port = process.env.ROMM_PORT ?? "8099";
const url = `http://localhost:${port}`;
const user = { username: "romora-test", password: "romora-test-pass", email: "test@romora.invalid" };
const compose = (...args) =>
  execFileSync("docker", ["compose", "-f", join(here, "docker-compose.yml"), ...args], { stdio: "inherit" });

if (process.argv.includes("--down")) {
  compose("down", "-v", "--remove-orphans");
  rmSync(join(here, "library"), { recursive: true, force: true });
  process.exit(0);
}

// 1. Library: three consoles, one game big enough to test resumed downloads, and a BIOS.
// (RomM only looks for a console's firmware when that console has games.)
const lib = join(here, "library");
rmSync(lib, { recursive: true, force: true });
const put = (rel, size, seed) => {
  const bytes = Buffer.alloc(size);
  for (let i = 0; i < size; i++) bytes[i] = (i * 31 + seed) & 0xff;
  mkdirSync(join(lib, rel, ".."), { recursive: true });
  writeFileSync(join(lib, rel), bytes);
};
put("roms/gba/Romora Test Quest (World).gba", 3 * 1024 * 1024, 7);
put("roms/snes/Tiny Test (USA).sfc", 512 * 1024, 11);
put("roms/psx/Romora Test Disc (USA).iso", 256 * 1024, 5);
put("bios/psx/scph1001.bin", 64 * 1024, 3);

// 2. Server.
compose("up", "-d", "--wait", "--force-recreate"); // recreate so the mount sees the fresh library
const deadline = Date.now() + 180_000;
for (;;) {
  try {
    if ((await fetch(`${url}/api/heartbeat`)).ok) break;
  } catch {}
  if (Date.now() > deadline) throw new Error("RomM did not start within 3 minutes");
  await new Promise((r) => setTimeout(r, 2000));
}

async function api(path, init = {}) {
  const res = await fetch(url + path, init);
  const text = await res.text();
  if (!res.ok) throw new Error(`${init.method ?? "GET"} ${path}: ${res.status} ${text}`);
  return text ? JSON.parse(text) : null;
}

// 3. First user (RomM lets anyone create the first admin) and an admin token for the scan.
// Cookie sessions need RomM's CSRF token (bearer requests, like Romora's, don't).
const csrf = (await fetch(`${url}/api/heartbeat`)).headers.getSetCookie().find((c) => c.startsWith("romm_csrftoken="));
const csrfToken = csrf?.split(";")[0].split("=").slice(1).join("=") ?? "";
const users = await fetch(`${url}/api/users`, {
  method: "POST",
  headers: { "content-type": "application/json", "x-csrftoken": csrfToken, cookie: `romm_csrftoken=${csrfToken}` },
  body: JSON.stringify({ ...user, role: "admin" }),
});
// 403 when the account already exists from an earlier run.
if (!users.ok && users.status !== 403) throw new Error(`create user: ${users.status} ${await users.text()}`);
const form = new URLSearchParams({
  grant_type: "password",
  username: user.username,
  password: user.password,
  scope: "me.read roms.read platforms.read assets.read assets.write firmware.read tasks.run",
});
const { access_token } = await api("/api/token", { method: "POST", body: form });
const auth = { authorization: `Bearer ${access_token}` };

// 4. Scan and wait until every game and the BIOS are in.
// No sources: RomM would still ask libretro's cover list, where a name close to a test game's
// stops that game's scan ("Tiny Test" and "Tiny Toon Adventures").
await api("/api/tasks/scan", { method: "POST", headers: { ...auth, "content-type": "application/json" }, body: JSON.stringify({ apis: [] }) });
for (const end = Date.now() + 120_000; ; ) {
  const page = await api("/api/roms?limit=10", { headers: auth });
  const items = page.items ?? page;
  const firmware = await api("/api/firmware", { headers: auth });
  if (items.length >= 3 && firmware.length >= 1) break;
  if (Date.now() > end) throw new Error(`scan found ${items.length} of 3 games and ${firmware.length} of 1 BIOS files`);
  await new Promise((r) => setTimeout(r, 2000));
}

const env = { ROMM_TEST_URL: url, ROMM_TEST_USER: user.username, ROMM_TEST_PASSWORD: user.password };
for (const [k, v] of Object.entries(env)) console.log(`${k}=${v}`);
if (process.env.GITHUB_ENV) appendFileSync(process.env.GITHUB_ENV, Object.entries(env).map(([k, v]) => `${k}=${v}\n`).join(""));
