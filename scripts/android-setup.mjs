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
import { cpSync, existsSync, readFileSync, writeFileSync } from "node:fs";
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

// Romora updates itself on Android: it downloads the new APK and opens Android's installer,
// which needs this permission (the player still confirms each install).
const manifest = join("src-tauri", "gen", "android", "app", "src", "main", "AndroidManifest.xml");
const installPermission = '<uses-permission android:name="android.permission.REQUEST_INSTALL_PACKAGES" />';
let manifestText = readFileSync(manifest, "utf8");
if (!manifestText.includes("REQUEST_INSTALL_PACKAGES")) {
  manifestText = manifestText.replace(/(\s*)<application/, `$1${installPermission}$1<application`);
  writeFileSync(manifest, manifestText);
}
console.log("Android install permission added.");

// Android only installs an update over the app when both are signed with the same key. When the
// release workflow provides Romora's key, every build type signs with it. The passwords are read
// from the environment at build time and never written into the project.
if (process.env.ROMORA_ANDROID_KEYSTORE) {
  const gradle = join("src-tauri", "gen", "android", "app", "build.gradle.kts");
  const text = readFileSync(gradle, "utf8");
  if (!text.includes('create("romora")')) {
    writeFileSync(
      gradle,
      `${text}
// Added by scripts/android-setup.mjs: one signing key for every Romora release.
android {
    signingConfigs {
        create("romora") {
            storeFile = file(System.getenv("ROMORA_ANDROID_KEYSTORE"))
            storePassword = System.getenv("ROMORA_ANDROID_KEYSTORE_PASSWORD")
            keyAlias = System.getenv("ROMORA_ANDROID_KEY_ALIAS") ?: "romora"
            keyPassword = System.getenv("ROMORA_ANDROID_KEYSTORE_PASSWORD")
        }
    }
    buildTypes {
        getByName("debug") { signingConfig = signingConfigs.getByName("romora") }
        getByName("release") { signingConfig = signingConfigs.getByName("romora") }
    }
}
`,
    );
  }
  console.log("Android release signing key set up.");
} else {
  console.log("No Android signing key given: the APK gets a one-off debug key.");
}
