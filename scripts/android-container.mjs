// EXPERIMENTAL: turns the Android project that `tauri android init` generated into the "app
// container" build, where emulator APKs run inside Romora instead of being installed into Android.
// Their private folders then sit in Romora's own storage, so save sync can reach them.
// Run after scripts/android-setup.mjs, only for the experimental build
// (.github/workflows/android-container.yml). Normal builds never run it.
//
// The engine is NewBlackbox (https://github.com/ALEX5402/NewBlackbox, Apache-2.0), pinned to one
// commit. Its modules are cloned next to the app and built from source. Its own Gradle file is
// replaced by a small one here, so it builds with the Android Gradle Plugin that Tauri uses.
//
// Env: ROMORA_CONTAINER_TARGET_SDK (optional) overrides the app's target SDK, to test whether
// the engine needs an older one (its demo app targets 28).
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const ENGINE_REPO = "https://github.com/ALEX5402/NewBlackbox.git";
const ENGINE_COMMIT = "89b5983"; // 2026-07-19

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

// 2. Its modules join the build. The two helper modules are plain Java libraries and keep their
// own build files; Bcore (the engine) gets one written for this project.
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

const ndkVersion = (() => {
  const home = process.env.NDK_HOME || process.env.ANDROID_NDK_LATEST_HOME;
  if (!home) return null;
  const props = join(home, "source.properties");
  if (!existsSync(props)) return null;
  return readFileSync(props, "utf8").match(/Pkg\.Revision\s*=\s*([\d.]+)/)?.[1] ?? null;
})();

writeFileSync(
  join(engine, "Bcore", "build.gradle"),
  `// Written by Romora's scripts/android-container.mjs in place of the engine's own.
apply plugin: 'com.android.library'

android {
    namespace 'top.niunaijun.blackbox'
    compileSdk 36
    ${ndkVersion ? `ndkVersion "${ndkVersion}"` : ""}
    defaultConfig {
        minSdk 24
        // The engine's own keep rules (its framework stand-ins under android.**, reflection
        // annotations) plus Romora's: R8 runs on Romora's release build.
        consumerProguardFiles 'proguard-rules.pro', 'romora-engine-keep.pro'
        ndk { abiFilters 'arm64-v8a' }
    }
    buildFeatures { aidl true; buildConfig false }
    externalNativeBuild { ndkBuild { path 'src/main/cpp/Android.mk' } }
    compileOptions {
        sourceCompatibility JavaVersion.VERSION_21
        targetCompatibility JavaVersion.VERSION_21
    }
    packaging { jniLibs { useLegacyPackaging true } }
    lint { abortOnError false; checkReleaseBuilds false }
}

dependencies {
    implementation fileTree(dir: 'libs', include: ['*.jar', '*.aar'])
    implementation 'com.google.android.material:material:1.12.0'
    implementation 'androidx.appcompat:appcompat:1.7.0'
    implementation 'com.moandjiezana.toml:toml4j:0.7.2'
    implementation 'com.github.tiann:FreeReflection:3.2.2'
    implementation project(':black-reflection')
    annotationProcessor project(':compiler')
}
`,
);
// The engine looks its classes up by name everywhere, and ships its own copies of Android's
// hidden classes (android.**, com.android.**): R8 must keep them all whole, or it rewrites calls
// to those stand-ins and the real framework classes are never reached ("parser apk error").
writeFileSync(
  join(engine, "Bcore", "romora-engine-keep.pro"),
  `-keep class top.niunaijun.** { *; }
-keep class black.** { *; }
-keep class me.weishu.reflection.** { *; }
-keep class mirror.** { *; }
-keep class android.** { *; }
-keep class com.android.** { *; }
-dontwarn **
`,
);
console.log(`Container engine build file written${ndkVersion ? ` (NDK ${ndkVersion})` : ""}.`);

// 2b. The engine's manifest asks for 226 permissions "in case" an app inside wants them: SMS,
// calls, contacts, calendar, location, accounts, launcher badges of a dozen phone makers, and
// made-up Google Play services names. Apps in the container only get what Romora itself
// declares, so it keeps what emulators and ports use (network, controllers, sound, staying
// awake, the engine's own service) and drops the rest. Its camera and other hardware
// "requirements" go too, and so does its VPN service, which Romora never turns on.
const KEEP_PERMISSIONS = new Set([
  "INTERNET", "ACCESS_NETWORK_STATE", "ACCESS_WIFI_STATE", "CHANGE_WIFI_MULTICAST_STATE",
  "VIBRATE", "WAKE_LOCK", "FOREGROUND_SERVICE", "FOREGROUND_SERVICE_SPECIAL_USE", "POST_NOTIFICATIONS",
  "MODIFY_AUDIO_SETTINGS", "RECORD_AUDIO", "BLUETOOTH_CONNECT", "KILL_BACKGROUND_PROCESSES",
].map((p) => `android.permission.${p}`));
const engineManifest = join(engine, "Bcore", "src", "main", "AndroidManifest.xml");
let engineText = readFileSync(engineManifest, "utf8");
let dropped = 0;
engineText = engineText.replace(/<uses-permission[\s\S]*?\/>/g, (tag) => {
  const name = tag.match(/android:name="([^"]+)"/)?.[1];
  if (name && KEEP_PERMISSIONS.has(name)) return tag;
  dropped++;
  return "";
});
engineText = engineText.replace(/<uses-feature[\s\S]*?\/>/g, "");
// Romora's own choice wins: no plain-HTTP traffic from Romora's Java side.
engineText = engineText.replace(/\s+android:usesCleartextTraffic="[^"]*"/g, "");
engineText = engineText.replace(/<service[^>]*BIND_VPN_SERVICE[\s\S]*?<\/service>/g, "");
writeFileSync(engineManifest, engineText);
console.log(`Container engine manifest: kept ${KEEP_PERMISSIONS.size} permissions, dropped ${dropped} entries.`);

// 3. Gradle: JitPack (FreeReflection), and no configuration cache (the engine's tasks predate it).
const rootGradle = join(project, "build.gradle.kts");
let rootText = readFileSync(rootGradle, "utf8");
if (!rootText.includes("jitpack.io")) {
  rootText = rootText.replace(/allprojects\s*\{\s*repositories\s*\{/, (m) => `${m}\n        maven("https://jitpack.io")`);
  writeFileSync(rootGradle, rootText);
}
const props = join(project, "gradle.properties");
writeFileSync(
  props,
  readFileSync(props, "utf8").replace(/org\.gradle\.configuration-cache=true/, "org.gradle.configuration-cache=false") +
    "\nandroid.useAndroidX=true\nandroid.enableJetifier=true\n",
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
writeFileSync(appGradle, appText);
writeFileSync(
  join(project, "app", "romora-container-keep.pro"),
  `# Added by scripts/android-container.mjs.
-keep class top.niunaijun.** { *; }
-keep class black.** { *; }
-keep class me.weishu.reflection.** { *; }
-keep class mirror.** { *; }
-keep class android.** { *; }
-keep class com.android.** { *; }
-dontwarn **
`,
);

// 5. Romora's Application starts the engine; the container plugin sits beside the other plugins.
const manifest = join(project, "app", "src", "main", "AndroidManifest.xml");
let manifestText = readFileSync(manifest, "utf8");
if (!manifestText.includes("RomoraApplication")) {
  manifestText = manifestText.replace(/<application(\s)/, `<application android:name="dev.romora.app.RomoraApplication"$1`);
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
