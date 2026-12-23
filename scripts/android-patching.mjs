// Every Android build carries the patcher; only the dependency-free provider dex is injected.
import { cpSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
export function wirePatching(app) {
const sources = join(app, "src", "main", "java", "dev", "romora", "app");
mkdirSync(sources, { recursive: true });
for (const name of ["ApkSavePatch.java", "PatchedApps.java"]) cpSync(join("src-tauri", "android-patch", name), join(sources, name));
cpSync(join("src-tauri", "android-patch", "provider"), join(app, "romora-save-provider"), { recursive: true });
cpSync(join("src-tauri", "android-patch", "keep.pro"), join(app, "romora-patch-keep.pro"));
const path = join(app, "build.gradle.kts");
const text = readFileSync(path, "utf8");
if (!text.includes("// Romora APK save patching")) writeFileSync(path, text + `
// Romora APK save patching. Pinned libraries; resource table and existing dex stay intact.
dependencies {
    implementation("io.github.reandroid:ARSCLib:1.3.8")
    implementation("com.android.tools.build:apksig:8.6.1")
}
android.buildTypes.configureEach { proguardFiles("romora-patch-keep.pro") }
val saveProviderBootClasspath = androidComponents.sdkComponents.bootClasspath
val saveProviderSdkDirectory = androidComponents.sdkComponents.sdkDirectory
val compileSaveProvider by tasks.registering(JavaCompile::class) {
    source(fileTree("romora-save-provider") { include("*.java") })
    classpath = files(saveProviderBootClasspath)
    destinationDirectory.set(layout.buildDirectory.dir("romora-save-provider/classes"))
    sourceCompatibility = "1.8"
    targetCompatibility = "1.8"
}
val jarSaveProvider by tasks.registering(Jar::class) {
    dependsOn(compileSaveProvider)
    from(compileSaveProvider.flatMap { it.destinationDirectory })
    archiveFileName.set("provider.jar")
    destinationDirectory.set(layout.buildDirectory.dir("romora-save-provider"))
}
val dexSaveProvider by tasks.registering(Exec::class) {
    dependsOn(jarSaveProvider)
    val dexDir = layout.buildDirectory.dir("romora-save-provider/dex")
    inputs.file(jarSaveProvider.flatMap { it.archiveFile })
    inputs.files(saveProviderBootClasspath)
    outputs.dir(dexDir)
    doFirst {
        dexDir.get().asFile.mkdirs()
        commandLine(saveProviderSdkDirectory.get().asFile.resolve("build-tools/" + android.buildToolsVersion + "/d8"),
            "--min-api", "26", "--lib", saveProviderBootClasspath.get().first().asFile,
            "--output", dexDir.get().asFile, jarSaveProvider.get().archiveFile.get().asFile)
    }
}
val stageSaveProvider by tasks.registering(Copy::class) {
    dependsOn(dexSaveProvider)
    from(layout.buildDirectory.file("romora-save-provider/dex/classes.dex"))
    into(layout.buildDirectory.dir("generated/save-provider-assets"))
    rename("classes.dex", "romora-save-provider.dex")
}
// AGP 9 rejects lazy Providers in SourceSet APIs. The preBuild dependency below
// explicitly orders generation before asset packaging on both AGP 8 and AGP 9.
android.sourceSets.getByName("main").assets.srcDir(layout.buildDirectory.dir("generated/save-provider-assets").get().asFile)
tasks.named("preBuild").configure { dependsOn(stageSaveProvider) }
`);
}
