plugins { id("com.android.application") version "8.6.1" }
android {
    namespace = "dev.romora.patchtest"
    compileSdk = 35
    defaultConfig { applicationId = "dev.romora.patchtest"; minSdk = 26; targetSdk = 35; versionCode = 1 }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_1_8; targetCompatibility = JavaVersion.VERSION_1_8 }
}

// Romora APK save patching. Pinned libraries; resource table and existing dex stay intact.
dependencies {
    implementation("io.github.reandroid:ARSCLib:1.3.8")
    implementation("com.android.tools.build:apksig:8.6.1")
}
val compileSaveProvider by tasks.registering(JavaCompile::class) {
    source(fileTree("romora-save-provider") { include("*.java") })
    classpath = files(android.bootClasspath)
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
    outputs.dir(dexDir)
    doFirst {
        dexDir.get().asFile.mkdirs()
        commandLine(android.sdkDirectory.resolve("build-tools/" + android.buildToolsVersion + "/d8"),
            "--min-api", "26", "--lib", android.bootClasspath.first(),
            "--output", dexDir.get().asFile, jarSaveProvider.get().archiveFile.get().asFile)
    }
}
val stageSaveProvider by tasks.registering(Copy::class) {
    dependsOn(dexSaveProvider)
    from(layout.buildDirectory.file("romora-save-provider/dex/classes.dex"))
    into(layout.buildDirectory.dir("generated/save-provider-assets"))
    rename("classes.dex", "romora-save-provider.dex")
}
android.sourceSets.getByName("main").assets.srcDir(layout.buildDirectory.dir("generated/save-provider-assets"))
tasks.named("preBuild").configure { dependsOn(stageSaveProvider) }
