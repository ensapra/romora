// Match the Android plugin in the generated Tauri project.
plugins { id("com.android.application") version "9.5.2" }
android {
    namespace = "dev.romora.patchtest"
    compileSdk = 35
    defaultConfig { applicationId = "dev.romora.patchtest"; minSdk = 26; targetSdk = 35; versionCode = 1 }
    // Shrunk like the app players get: R8 once broke classes the patcher's libraries need.
    buildTypes { getByName("debug") { isMinifyEnabled = true } }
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
