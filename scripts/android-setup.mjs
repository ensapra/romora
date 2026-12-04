// Adjusts the Android project that `tauri android init` generates. Run right after it.
//
// `tauri android init` ships Tauri's own launcher icon and never reads src-tauri/icons, so
// Romora's adaptive icon (foreground, background, monochrome) and legacy mipmaps are copied
// over the template's here.
//
// Emulator apps cannot read Romora's own folders, so Romora hands them each ROM as a
// content:// link through the FileProvider that Tauri's template declares. The template
// only shares external storage and the cache; this lets it share any file Romora can read.
// Nothing is shared until Romora grants a link for one file to the app starting the game.
import { cpSync, existsSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const res = join("src-tauri", "gen", "android", "app", "src", "main", "res");
if (!existsSync(join(res, "xml"))) {
  console.error(`${res} is missing: run \`tauri android init\` first.`);
  process.exit(1);
}

cpSync(join("src-tauri", "icons", "android"), res, { recursive: true });
console.log("Android launcher icons copied.");

writeFileSync(
  join(res, "xml", "file_paths.xml"),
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
