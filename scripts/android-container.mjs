// EXPERIMENTAL: turns the Android project that `tauri android init` generated into the "app
// container" build, where emulator APKs run inside Romora instead of being installed into Android.
// Their private folders then sit in Romora's own storage, so save sync can reach them.
// Run after scripts/android-setup.mjs, only for the experimental build
// (.github/workflows/android-container.yml). Normal builds never run it.
//
// The engine is WhiteBox (https://github.com/ensapra/WhiteBox, Apache-2.0), Romora's slimmed-down
// fork of NewBlackbox, pinned to one commit. Its modules are cloned next to the app and built
// from source. The fork already carries the clean-up (no log upload, 13 permissions, keep rules,
// a self-contained build file), so nothing here patches it.
//
// Env: ROMORA_CONTAINER_TARGET_SDK (optional) overrides the app's target SDK, to test whether
// the engine needs an older one (its demo app targets 28).
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const ENGINE_REPO = "https://github.com/ensapra/WhiteBox.git";
const ENGINE_COMMIT = "661e1dd7519b5a71fd4ab103dcef36b6c5365e72"; // 2026-12-13 (dark splash)

const project = join("src-tauri", "gen", "android");
const engine = join(project, "container-engine");
if (!existsSync(join(project, "app"))) {
  console.error(`${project} is missing: run \`tauri android init\` first.`);
  process.exit(1);
}

// 1. The engine's source, at the pinned commit.
rmSync(engine, { recursive: true, force: true });
execFileSync("git", ["clone", "--quiet", "--filter=blob:none", ENGINE_REPO, engine], { stdio: "inherit" });
execFileSync("git", ["-C", engine, "checkout", "--quiet", ENGINE_COMMIT], { stdio: "inherit" });
console.log(`Container engine checked out at ${ENGINE_COMMIT}.`);

// 2. Its modules join the build.
const settings = join(project, "settings.gradle");
let settingsText = readFileSync(settings, "utf8");
if (!settingsText.includes(":Bcore")) {
  settingsText += `
// Added by scripts/android-container.mjs (experimental app container).
include ':Bcore', ':black-reflection', ':compiler'
project(':Bcore').projectDir = file('container-engine/Bcore')
project(':black-reflection').projectDir = file('container-engine/black-reflection')
project(':compiler').projectDir = file('container-engine/compiler')
`;
  writeFileSync(settings, settingsText);
}

// 3. Gradle: JitPack (FreeReflection), and no configuration cache (the engine's tasks predate it).
const rootGradle = join(project, "build.gradle.kts");
let rootText = readFileSync(rootGradle, "utf8");
if (!rootText.includes("jitpack.io")) {
  // Google's mirror of Maven Central first: Maven Central often answers CI runners with 429.
  rootText = rootText.replace(
    /allprojects\s*\{\s*repositories\s*\{/,
    (m) => `${m}\n        maven("https://maven-central.storage-download.googleapis.com/maven2/")\n        maven("https://jitpack.io")`,
  );
  writeFileSync(rootGradle, rootText);
}
const props = join(project, "gradle.properties");
writeFileSync(
  props,
  readFileSync(props, "utf8").replace(/org\.gradle\.configuration-cache=true/, "org.gradle.configuration-cache=false") +
    "\nandroid.useAndroidX=true\nandroid.enableJetifier=true\n" +
    // ROMORA_CONTAINER_ABIS=x86_64 builds the engine for the CI emulator instead of phones.
    (process.env.ROMORA_CONTAINER_ABIS ? `whitebox.abis=${process.env.ROMORA_CONTAINER_ABIS}\n` : ""),
);

// 4. The app depends on the engine; optionally an older target SDK.
const appGradle = join(project, "app", "build.gradle.kts");
let appText = readFileSync(appGradle, "utf8");
if (!appText.includes('project(":Bcore")')) {
  appText += `
// Added by scripts/android-container.mjs (experimental app container).
dependencies { implementation(project(":Bcore")) }
android {
    // Installs next to the normal Romora instead of over it, with its own folders.
    defaultConfig { applicationIdSuffix = ".container" }
    packaging { jniLibs { useLegacyPackaging = true } }
    // The old target SDK is on purpose (see ROMORA_CONTAINER_TARGET_SDK); this build never goes to Google Play.
    lint { disable += "ExpiredTargetSdkVersion" }
}
`;
}
const targetSdk = process.env.ROMORA_CONTAINER_TARGET_SDK;
if (targetSdk) {
  if (!/^\d+$/.test(targetSdk)) {
    console.error(`ROMORA_CONTAINER_TARGET_SDK must be a number, got ${targetSdk}`);
    process.exit(1);
  }
  appText = appText.replace(/targetSdk\s*=\s*\d+/, `targetSdk = ${targetSdk}`);
}
// Each test build gets a higher versionCode (CI run number), so it installs over the last one.
const runCode = process.env.ROMORA_CONTAINER_VERSION_CODE;
if (runCode && /^\d+$/.test(runCode) && !appText.includes("Romora container versionCode")) {
  appText += `\n// Romora container versionCode\nandroid { defaultConfig { versionCode = ${runCode} } }\n`;
}
writeFileSync(appGradle, appText);

// 5. Romora's Application starts the engine; the container plugin sits beside the other plugins.
const manifest = join(project, "app", "src", "main", "AndroidManifest.xml");
let manifestText = readFileSync(manifest, "utf8");
if (!manifestText.includes("RomoraApplication")) {
  manifestText = manifestText.replace(/<application(\s)/, `<application android:name="dev.romora.app.RomoraApplication"$1`);
  // Test hook for the CI emulator (ContainerTestReceiver.kt); only the shell and system may call it.
  manifestText = manifestText.replace(
    /<\/application>/,
    `    <receiver android:name="dev.romora.app.ContainerTestReceiver" android:exported="true" android:permission="android.permission.DUMP" />\n` +
      // Ends the engine once every card of Romora is swiped away (ContainerTaskService.kt).
      `    <service android:name="dev.romora.app.ContainerTaskService" android:exported="false" android:stopWithTask="false" />\n    </application>`,
  );
  writeFileSync(manifest, manifestText);
}
const activity = findFile(join(project, "app", "src", "main", "java"), "MainActivity.kt");
const kotlinDir = activity ? activity.slice(0, activity.lastIndexOf("MainActivity.kt")) : null;
if (!kotlinDir) {
  console.error("MainActivity.kt is missing: run `tauri android init` first.");
  process.exit(1);
}
for (const file of readdirSync(join("src-tauri", "android-container")).filter((f) => f.endsWith(".kt"))) {
  cpSync(join("src-tauri", "android-container", file), join(kotlinDir, file));
}
// Romora's look for the engine's launch splash (Android lets the app override library colors).
cpSync(join("src-tauri", "android-container", "res"), join(project, "app", "src", "main", "res"), { recursive: true });
console.log(`App container wired in${targetSdk ? ` (target SDK ${targetSdk})` : ""}.`);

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
