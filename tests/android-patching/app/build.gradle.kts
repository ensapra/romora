// Match the Android plugin in the generated Tauri project.
plugins { id("com.android.application") version "9.5.2" }
android {
    namespace = "dev.romora.patchtest"
    compileSdk = 35
    defaultConfig { applicationId = "dev.romora.patchtest"; minSdk = 26; targetSdk = 35; versionCode = 1 }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_1_8; targetCompatibility = JavaVersion.VERSION_1_8 }
}

// Host tests resolve their own JVM classpath instead of searching Gradle's cache layout.
val patchHostClasspath = configurations.create("patchHostClasspath") {
    isCanBeConsumed = false
    isCanBeResolved = true
}
dependencies {
    add(patchHostClasspath.name, "io.github.reandroid:ARSCLib:1.3.8")
    add(patchHostClasspath.name, "com.android.tools.build:apksig:8.6.1")
}
val compilePatchHostTests = tasks.register<JavaCompile>("compilePatchHostTests") {
    source(rootProject.file("../../src-tauri/android-patch/ApkSavePatch.java"), rootProject.file("ApkSavePatchTest.java"))
    classpath = patchHostClasspath
    destinationDirectory.set(layout.buildDirectory.dir("patch-host-tests/classes"))
    options.release.set(21)
}
tasks.register<JavaExec>("testPatchHost") {
    dependsOn("assembleDebug", compilePatchHostTests)
    classpath = files(compilePatchHostTests.flatMap { it.destinationDirectory }, patchHostClasspath)
    mainClass.set("dev.romora.app.ApkSavePatchTest")
    doFirst {
        args(layout.buildDirectory.file("outputs/apk/debug/app-debug.apk").get().asFile,
            layout.buildDirectory.file("patch-host-tests/patched.apk").get().asFile,
            providers.gradleProperty("patchTestKeystore").get())
    }
}

// Romora APK save patching. Pinned libraries; resource table and existing dex stay intact.
dependencies {
    implementation("io.github.reandroid:ARSCLib:1.3.8")
    implementation("com.android.tools.build:apksig:8.6.1")
}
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
