// Where catalog files live. Ports sit in one folder per console, named with the RomM platform slug of
// the port's first game (`catalog/ports/n64/zelda64recomp.toml`), the same names RomM uses for its
// ROM folders. Emulators stay flat in `catalog/emulators/`.
import { readdirSync } from "node:fs";
import { join } from "node:path";

// Built with join so they compare equal to the paths `manifests` returns on Windows too.
export const PORTS = join("catalog", "ports");
export const EMULATORS = join("catalog", "emulators");

/** Every `.toml` under `dir`, subfolders included, in a stable order. */
export function manifests(dir) {
  return readdirSync(dir, { withFileTypes: true })
    .sort((a, b) => a.name.localeCompare(b.name))
    .flatMap((entry) => {
      const path = join(dir, entry.name);
      if (entry.isDirectory()) return manifests(path);
      return entry.isFile() && entry.name.endsWith(".toml") ? [path] : [];
    });
}

/** The console folder a port belongs in: its first game's RomM platform slug. */
export const consoleOf = (m) => m.games?.[0]?.platform;

/** The path a port with this id and console belongs at. */
export const portPath = (id, platform) => join(PORTS, platform, `${id}.toml`);
