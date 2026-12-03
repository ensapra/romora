// Adjusts the Android project that `tauri android init` generates. Run right after it.
//
// Emulator apps cannot read Romora's own folders, so Romora hands them each ROM as a
// content:// link through the FileProvider that Tauri's template declares. The template
// only shares external storage and the cache; this lets it share any file Romora can read.
// Nothing is shared until Romora grants a link for one file to the app starting the game.
import { existsSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const res = join("src-tauri", "gen", "android", "app", "src", "main", "res", "xml");
if (!existsSync(res)) {
  console.error(`${res} is missing: run \`tauri android init\` first.`);
  process.exit(1);
}

writeFileSync(
  join(res, "file_paths.xml"),
  `<?xml version="1.0" encoding="utf-8"?>
<paths xmlns:android="http://schemas.android.com/apk/res/android">
  <files-path name="files" path="." />
  <cache-path name="cache" path="." />
  <external-path name="external" path="." />
  <external-files-path name="external_files" path="." />
  <!-- App data outside files/ (Romora's default games folder), and SD cards. -->
  <root-path name="root" path="." />
</paths>
`,
);
console.log("Android FileProvider paths written.");
