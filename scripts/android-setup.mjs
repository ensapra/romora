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
import { cpSync, existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { wirePatching } from "./android-patching.mjs";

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

// The save bridge Romora adds to the apps it installs (docs/android-patching.md). Its build tasks
// use the script around them, which Gradle's configuration cache doesn't allow.
wirePatching(join("src-tauri", "gen", "android", "app"));
const props = join("src-tauri", "gen", "android", "gradle.properties");
writeFileSync(props, readFileSync(props, "utf8").replace("org.gradle.configuration-cache=true", "org.gradle.configuration-cache=false"));

// Google's mirror of Maven Central first: Maven Central often answers CI runners with 429.
const mirror = "https://maven-central.storage-download.googleapis.com/maven2/";
const rootGradle = join("src-tauri", "gen", "android", "build.gradle.kts");
const rootText = readFileSync(rootGradle, "utf8");
if (!rootText.includes(mirror)) {
  writeFileSync(rootGradle, rootText.replace(/allprojects\s*\{\s*repositories\s*\{/, (m) => `${m}\n        maven("${mirror}")`));
}

// Romora installs its own updates and the emulators its Addons list on Android: it downloads the APK
// and opens Android's install screen (the player still confirms each install), and Remove opens
// Android's uninstall screen. Android 11+ only lets Romora see whether an app is installed when
// it may see that app. Romora reads each emulator's app id from the APK it downloads, which can
// differ from the Addon's, so it asks to see all apps (QUERY_ALL_PACKAGES; Romora is not on
// Google Play, whose policy limits it). Every package in the default Addons' data files is also listed under <queries>.
const manifest = join("src-tauri", "gen", "android", "app", "src", "main", "AndroidManifest.xml");
let manifestText = readFileSync(manifest, "utf8");
const beforeApplication = (line) => {
  manifestText = manifestText.replace(/(\s*)<application/, `$1${line}$1<application`);
};
for (const permission of ["REQUEST_INSTALL_PACKAGES", "REQUEST_DELETE_PACKAGES", "QUERY_ALL_PACKAGES"]) {
  if (!manifestText.includes(permission)) {
    beforeApplication(`<uses-permission android:name="android.permission.${permission}" />`);
  }
}
// "All files access": games and saves live in a shared Romora folder that emulator apps such as
// RetroArch can open by path. The player allows it once in Android's settings (welcome flow).
for (const [permission, maxSdk] of [["MANAGE_EXTERNAL_STORAGE"], ["WRITE_EXTERNAL_STORAGE", 29], ["READ_EXTERNAL_STORAGE", 32]]) {
  if (!manifestText.includes(`android.permission.${permission}"`)) {
    const limit = maxSdk ? ` android:maxSdkVersion="${maxSdk}"` : "";
    beforeApplication(`<uses-permission android:name="android.permission.${permission}"${limit} />`);
  }
}
// The game watch (GameWatchService.kt): while a game Romora started is open, a foreground
// service keeps Romora running, with a notification, so the game's saves sync with RomM as soon
// as it closes. "Usage access" (PACKAGE_USAGE_STATS, which the player allows in Android's
// settings, never asked by a prompt) lets it see the game leave the screen; without it, saves
// sync when the player is back in Romora. Romora is not on Google Play, whose policy limits both.
if (!/xmlns:tools=/.test(manifestText)) {
  manifestText = manifestText.replace(/<manifest(\s)/, `<manifest xmlns:tools="http://schemas.android.com/tools"$1`);
}
for (const permission of ["FOREGROUND_SERVICE", "FOREGROUND_SERVICE_SPECIAL_USE", "POST_NOTIFICATIONS"]) {
  if (!manifestText.includes(`android.permission.${permission}"`)) {
    beforeApplication(`<uses-permission android:name="android.permission.${permission}" />`);
  }
}
if (!manifestText.includes("android.permission.PACKAGE_USAGE_STATS")) {
  beforeApplication(`<uses-permission android:name="android.permission.PACKAGE_USAGE_STATS" tools:ignore="ProtectedPermissions" />`);
}
if (!manifestText.includes("GameWatchService")) {
  const service = `<service android:name="dev.romora.app.GameWatchService" android:exported="false" android:foregroundServiceType="specialUse"><property android:name="android.app.PROPERTY_SPECIAL_USE_FGS_SUBTYPE" android:value="Keeps Romora running while a game it started is open, so the game's saves sync to the player's RomM server when it closes." /></service>`;
  manifestText = manifestText.replace(/<\/application>/, `${service}</application>`);
}
// The background save check (SaveCheck.kt): Android starts it now and then, also after a restart
// of the device (RECEIVE_BOOT_COMPLETED), with a connection (ACCESS_NETWORK_STATE).
for (const permission of ["RECEIVE_BOOT_COMPLETED", "ACCESS_NETWORK_STATE"]) {
  if (!manifestText.includes(`android.permission.${permission}"`)) {
    beforeApplication(`<uses-permission android:name="android.permission.${permission}" />`);
  }
}
if (!manifestText.includes("SaveCheckJob")) {
  const job = `<service android:name="dev.romora.app.SaveCheckJob" android:exported="false" android:permission="android.permission.BIND_JOB_SERVICE" />`;
  manifestText = manifestText.replace(/<\/application>/, `${job}</application>`);
}
// "Sync as soon as I close a game" (SaveWatchService.kt): keeps Romora running, also from a
// restart of the device and after Romora updated itself.
if (!manifestText.includes("SaveWatchService")) {
  const service = `<service android:name="dev.romora.app.SaveWatchService" android:exported="false" android:foregroundServiceType="specialUse"><property android:name="android.app.PROPERTY_SPECIAL_USE_FGS_SUBTYPE" android:value="Keeps Romora running, when the player turned that on, so a game's saves sync to their RomM server as soon as it closes." /></service>`;
  const starts = `<receiver android:name="dev.romora.app.SaveWatchStart" android:exported="false"><intent-filter><action android:name="android.intent.action.BOOT_COMPLETED" /><action android:name="android.intent.action.MY_PACKAGE_REPLACED" /></intent-filter></receiver>`;
  manifestText = manifestText.replace(/<\/application>/, `${service}${starts}</application>`);
}
const packages = profilePackages();
if (packages.length && !manifestText.includes("<queries>")) {
  beforeApplication(`<queries>${packages.map((p) => `<package android:name="${p}" />`).join("")}</queries>`);
}
// Game shortcuts (src/shortcuts.rs): `romora://play/<game id>` links open Romora. Front ends
// that open a `.romora` file name MainActivity directly, so they need no filter.
if (!manifestText.includes('android:scheme="romora"')) {
  const filter = `<intent-filter><action android:name="android.intent.action.VIEW" /><category android:name="android.intent.category.DEFAULT" /><category android:name="android.intent.category.BROWSABLE" /><data android:scheme="romora" android:host="play" /></intent-filter>`;
  const main = manifestText.match(/<activity[^>]*\.MainActivity"[\s\S]*?<\/activity>/);
  if (!main) {
    console.error(`${manifest}: MainActivity not found, cannot add the romora:// link.`);
    process.exit(1);
  }
  manifestText = manifestText.replace(main[0], main[0].replace(/<\/activity>$/, `${filter}</activity>`));
}
// Two screens (SecondScreen.kt): the art's own activity, in a task of its own so it can sit on the
// other screen. Romora moves between screens of different pixel densities, which would restart its
// activity, and with it the whole app, unless it says it handles that itself.
if (!manifestText.includes("GameArtActivity")) {
  const art = `<activity android:name="dev.romora.app.GameArtActivity" android:exported="false" android:launchMode="singleTask" android:taskAffinity="dev.romora.app.art" android:excludeFromRecents="true" android:resizeableActivity="true" android:theme="@android:style/Theme.Black.NoTitleBar.Fullscreen" android:configChanges="orientation|screenSize|smallestScreenSize|screenLayout|density|uiMode|keyboard|keyboardHidden|navigation" />`;
  manifestText = manifestText.replace(/<\/application>/, `${art}</application>`);
  const changes = /(<activity[^>]*android:configChanges=")([^"]*)("[^>]*\.MainActivity"|"[^>]*>)/;
  if (!changes.test(manifestText)) {
    console.error(`${manifest}: MainActivity's configChanges not found, cannot let it move between screens.`);
    process.exit(1);
  }
  manifestText = manifestText.replace(changes, (_, before, list, after) => before + [...new Set([...list.split("|"), "density", "navigation", "touchscreen"])].join("|") + after);
}
// Romora's own folders (games, saves, BIOS) in the Files app, so players can copy and move
// files there (RomoraDocumentsProvider.kt). Only the system's Files app and pickers may bind it.
if (!manifestText.includes("RomoraDocumentsProvider")) {
  const provider = `<provider android:name="dev.romora.app.RomoraDocumentsProvider" android:authorities="\${applicationId}.documents" android:exported="true" android:grantUriPermissions="true" android:permission="android.permission.MANAGE_DOCUMENTS"><intent-filter><action android:name="android.content.action.DOCUMENTS_PROVIDER" /></intent-filter></provider>`;
  manifestText = manifestText.replace(/<\/application>/, `${provider}</application>`);
}
writeFileSync(manifest, manifestText);
console.log(`Android install permissions and ${packages.length} app queries added.`);

/** Every Android build's package in the data files (`entries.json`) of the default Addons,
 * sorted and without repeats. Apps other Addons list are covered by QUERY_ALL_PACKAGES. */
function profilePackages() {
  const found = new Set();
  const { preinstalled } = JSON.parse(readFileSync(join("addons", "defaults.json"), "utf8"));
  const files = preinstalled.map((id) => join("addons", id, "entries.json")).filter((f) => existsSync(f));
  for (const entry of files.flatMap((f) => JSON.parse(readFileSync(f, "utf8")))) {
    for (const build of entry.builds ?? []) {
      const p = build.android?.package;
      if (typeof p === "string" && /^[A-Za-z0-9_.]+$/.test(p)) found.add(p);
    }
  }
  return [...found].sort();
}

// Password managers see Romora's page as "tauri.localhost" (Tauri's fixed page address), so
// their "Save password?" prompt on the RomM sign-in named the wrong site, and an entry saved
// there would be offered to every other Tauri app. Romora keeps the sign-in itself, so the
// WebView is left out of Android autofill (Pau, 2026-12-08).
const activity = findFile(join("src-tauri", "gen", "android", "app", "src", "main", "java"), "MainActivity.kt");
if (!activity) {
  console.error("MainActivity.kt is missing: run `tauri android init` first.");
  process.exit(1);
}
let activityText = readFileSync(activity, "utf8");
if (!activityText.includes("IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS")) {
  const opening = /class MainActivity\s*:\s*TauriActivity\(\)\s*\{/;
  if (!opening.test(activityText)) {
    console.error(`${activity}: unexpected MainActivity, cannot turn off autofill.`);
    process.exit(1);
  }
  activityText = activityText.replace(
    opening,
    (m) => `${m}
  override fun onWebViewCreate(webView: android.webkit.WebView) {
    super.onWebViewCreate(webView)
    if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.O) {
      webView.importantForAutofill = android.view.View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
    }
  }
`,
  );
  writeFileSync(activity, activityText);
}
console.log("Android autofill turned off for Romora's page.");

// Android only installs an update over the app when both are signed with the same key. When the
// release workflow provides Romora's key, every build type signs with it. The passwords are read
// from the environment at build time and never written into the project. Without the key, the
// release build signs with the debug key so the APK still installs (it just can't update an
// earlier install).
//
// Releases ship the release build: the debug build carries an unoptimized Rust library with full
// debug info (about 275 MB of the APK). R8 shrinking stays off, because Romora's Kotlin plugins
// are looked up by name at run time and the Java side is only a few MB anyway. Tauri's release
// build still ran R8 (0.1.37-beta.1 shipped without RomShare and ApkInstall, which only Rust
// calls), so romora-keep.pro also keeps every Romora Kotlin class whole, whatever runs R8.
// scripts/android-check-apk.mjs checks the built APK for them.
writeFileSync(
  join("src-tauri", "gen", "android", "app", "romora-keep.pro"),
  `# Added by scripts/android-setup.mjs: Rust and Tauri look these up by name at run time.
-keep class dev.romora.app.** { *; }
-keep class androidx.core.content.FileProvider { *; }
`,
);
const gradle = join("src-tauri", "gen", "android", "app", "build.gradle.kts");
const gradleText = readFileSync(gradle, "utf8");
if (!gradleText.includes("Added by scripts/android-setup.mjs")) {
  const key = process.env.ROMORA_ANDROID_KEYSTORE;
  const signingConfigs = key
    ? `
    signingConfigs {
        create("romora") {
            storeFile = file(System.getenv("ROMORA_ANDROID_KEYSTORE"))
            storePassword = System.getenv("ROMORA_ANDROID_KEYSTORE_PASSWORD")
            keyAlias = System.getenv("ROMORA_ANDROID_KEY_ALIAS") ?: "romora"
            keyPassword = System.getenv("ROMORA_ANDROID_KEYSTORE_PASSWORD")
        }
    }`
    : "";
  const signing = key ? "romora" : "debug";
  writeFileSync(
    gradle,
    `${gradleText}
// Added by scripts/android-setup.mjs: signing and shrinking for Romora's builds.
android {${signingConfigs}
    buildTypes {
        getByName("debug") { signingConfig = signingConfigs.getByName("${signing}") }
        getByName("release") {
            signingConfig = signingConfigs.getByName("${signing}")
            isMinifyEnabled = false
            isShrinkResources = false
            proguardFiles("romora-keep.pro")
        }
    }
}
`,
  );
}
console.log(
  process.env.ROMORA_ANDROID_KEYSTORE
    ? "Android release signing key set up."
    : "No Android signing key given: the APK gets a one-off debug key.",
);

/** The first file called `name` under `dir`. */
function findFile(dir, name) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) {
      const found = findFile(path, name);
      if (found) return found;
    } else if (entry.name === name) {
      return path;
    }
  }
  return null;
}
