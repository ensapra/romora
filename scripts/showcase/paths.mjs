import { existsSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

export const root = fileURLToPath(new URL("../..", import.meta.url));
/** Everything made while filming (not in git). */
export const work = process.env.ROMORA_SHOWCASE_DIR ?? join(root, "build-showcase");
export const cacheDir = join(work, "pictures");
export const takesDir = join(work, "takes");

/** Frame-by-frame drawing needs Chromium's headless shell, which Playwright installs. */
export function headlessShell() {
  if (process.env.ROMORA_TEST_CHROMIUM) return process.env.ROMORA_TEST_CHROMIUM;
  const store = process.env.PLAYWRIGHT_BROWSERS_PATH ?? join(homedir(), ".cache", "ms-playwright");
  for (const dir of existsSync(store) ? readdirSync(store).filter((d) => d.startsWith("chromium_headless_shell-")).sort().reverse() : [])
    for (const sub of readdirSync(join(store, dir)))
      for (const name of ["chrome-headless-shell", "headless_shell", "chrome-headless-shell.exe"])
        if (existsSync(join(store, dir, sub, name))) return join(store, dir, sub, name);
  throw new Error("No Chromium headless shell: run `npx playwright install chromium`, or set ROMORA_TEST_CHROMIUM to one.");
}
export const ffmpeg = process.env.FFMPEG ?? "ffmpeg";
