// Adds the app container (EXPERIMENTAL, off until the player switches it on) to the Android
// project that `tauri android init` generated: emulator APKs can then run inside Romora instead of
// being installed into Android. Their private folders sit in Romora's own storage, so save sync
// can reach them. Every Android build runs it, after scripts/android-setup.mjs.
//
// The engine is WhiteBox (https://github.com/ensapra/WhiteBox, Apache-2.0), Romora's slimmed-down
// fork of NewBlackbox, pinned to one commit. Its modules are cloned next to the app and built
// from source. The fork already carries the clean-up (no log upload, 13 permissions, keep rules,
// a self-contained build file), so nothing here patches it.
//
// Env (CI tests only): ROMORA_CONTAINER_TARGET_SDK overrides the app's target SDK;
// ROMORA_CONTAINER_TEST=1 adds the emulator test hook and starts the engine without the switch.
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
// Added by scripts/android-container.mjs (app container).
dependencies { implementation(project(":Bcore")) }
android {
    packaging { jniLibs { useLegacyPackaging = true } }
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

// 5. Romora's Application starts the engine; the container plugin sits beside the other plugins.
const manifest = join(project, "app", "src", "main", "AndroidManifest.xml");
let manifestText = readFileSync(manifest, "utf8");
const testBuild = process.env.ROMORA_CONTAINER_TEST === "1";
if (!manifestText.includes("RomoraApplication")) {
  manifestText = manifestText.replace(/<application(\s)/, `<application android:name="dev.romora.app.RomoraApplication"$1`);
  // Ends the engine once every card of Romora is swiped away (ContainerTaskService.kt).
  let extra = `    <service android:name="dev.romora.app.ContainerTaskService" android:exported="false" android:stopWithTask="false" />\n`;
  if (testBuild) {
    // CI emulator tests only (ContainerTestReceiver.kt): only the shell and system may call it,
    // and the engine runs without the Settings switch.
    extra +=
      `    <receiver android:name="dev.romora.app.ContainerTestReceiver" android:exported="true" android:permission="android.permission.DUMP" />\n` +
      `    <meta-data android:name="dev.romora.container.force_on" android:value="true" />\n`;
  }
  manifestText = manifestText.replace(/<\/application>/, `${extra}    </application>`);
  writeFileSync(manifest, manifestText);
}
const activity = findFile(join(project, "app", "src", "main", "java"), "MainActivity.kt");
const kotlinDir = activity ? activity.slice(0, activity.lastIndexOf("MainActivity.kt")) : null;
if (!kotlinDir) {
  console.error("MainActivity.kt is missing: run `tauri android init` first.");
  process.exit(1);
}
for (const dir of [join("src-tauri", "android-container"), ...(testBuild ? [join("src-tauri", "android-container", "test")] : [])]) {
  for (const file of readdirSync(dir).filter((f) => f.endsWith(".kt"))) cpSync(join(dir, file), join(kotlinDir, file));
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
