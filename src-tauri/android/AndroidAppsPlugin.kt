package dev.romora.app

import android.app.Activity
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.Drawable
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.Settings
import android.util.Base64
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.ByteArrayOutputStream
import java.io.File

@InvokeArg
class PackagesArgs {
  var packages: Array<String> = arrayOf()
}

@InvokeArg
class PackageArgs {
  lateinit var packageName: String
}

@InvokeArg
class PermissionArgs {
  lateinit var kind: String
}

@InvokeArg
class AppApkArgs {
  lateinit var path: String
}

/**
 * Emulators on Android are apps of their own (see src/platform/applications.rs). Romora
 * downloads their APKs through its download queue; this tells which catalog apps are installed,
 * opens Android's install screen for a downloaded APK and its uninstall screen for Remove.
 * Android 11+ hides other apps unless asked: the manifest asks to see all of them, so an app id
 * read from a download is found even when the catalog names another (scripts/android-setup.mjs).
 */
@TauriPlugin
class AndroidAppsPlugin(private val activity: Activity) : Plugin(activity) {

  /** The asked-for packages that are installed, each with its version name, install times and app icon. */
  @Command
  fun installedPackages(invoke: Invoke) {
    val asked = invoke.parseArgs(PackagesArgs::class.java).packages
    val found = JSArray()
    for (name in asked) {
      val info = installedInfo(name) ?: continue
      found.put(JSObject().apply {
        put("package", name)
        put("version", info.versionName ?: "")
        put("installed_at", info.firstInstallTime)
        put("updated_at", info.lastUpdateTime)
        iconOf(info)?.let { put("icon", it) }
      })
    }
    invoke.resolve(JSObject().apply { put("installed", found) })
  }

  /**
   * The launcher icon inside an APK Romora downloaded, for an emulator not installed yet
   * (or whose install the player declined). Null when the APK has none Android can read.
   */
  @Command
  fun apkIcon(invoke: Invoke) {
    try {
      val apk = ownApk(invoke.parseArgs(AppApkArgs::class.java).path)
      val url = cachedIcon("apk:" + apk.path, apk.lastModified()) {
        val app = archiveInfo(apk, 0)?.applicationInfo ?: return@cachedIcon null
        // Android reads the icon from the file only when told where the file is.
        app.sourceDir = apk.path
        app.publicSourceDir = apk.path
        activity.packageManager.getApplicationIcon(app)
      }
      invoke.resolve(JSObject().apply { url?.let { put("icon", it) } })
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not read the APK")
    }
  }

  /** Icons already drawn, by package (or APK) and the time it was last changed. */
  private val icons = HashMap<String, Pair<Long, String?>>()

  /** The app's own launcher icon as a small PNG data URL, as Android shows it. */
  private fun iconOf(info: PackageInfo): String? =
    cachedIcon(info.packageName, info.lastUpdateTime) { activity.packageManager.getApplicationIcon(info.packageName) }

  private fun cachedIcon(key: String, changed: Long, load: () -> Drawable?): String? {
    icons[key]?.takeIf { it.first == changed }?.let { return it.second }
    val url = try {
      load()?.let { drawable ->
        val size = 96
        val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        drawable.setBounds(0, 0, size, size)
        drawable.draw(Canvas(bitmap))
        val png = ByteArrayOutputStream().also { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
        bitmap.recycle()
        "data:image/png;base64," + Base64.encodeToString(png, Base64.NO_WRAP)
      }
    } catch (e: Exception) {
      null
    }
    icons[key] = changed to url
    return url
  }

  /**
   * The special permissions Romora asks for in its welcome flow: "Install unknown apps" (for
   * emulators and its own updates) and "All files access" (games and saves shared with emulators),
   * and "Usage access" (saves sync as soon as a game closes).
   */
  @Command
  fun permissions(invoke: Invoke) {
    invoke.resolve(JSObject().apply {
      put("install_apps", ApkInstall.mayInstall(activity))
      put("all_files", allFiles())
      put("usage_access", GameWatch.hasUsageAccess(activity))
      put("storage", Environment.getExternalStorageDirectory().absolutePath)
    })
  }

  /** Opens Android's settings screen for one of those permissions; the player allows it there. */
  @Command
  fun openPermissionSettings(invoke: Invoke) {
    try {
      val intent = when (invoke.parseArgs(PermissionArgs::class.java).kind) {
        "install_apps" -> ApkInstall.permissionIntent(activity)
        "all_files" -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
          Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:${activity.packageName}"))
        } else {
          Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${activity.packageName}"))
        }
        // Lets the game watch see a game leave the screen (GameWatchService.kt).
        "usage_access" -> Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS)
        else -> throw IllegalArgumentException("Unknown permission")
      }
      activity.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open Android's settings")
    }
  }

  private fun allFiles(): Boolean =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      Environment.isExternalStorageManager()
    } else {
      activity.checkSelfPermission(android.Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED
    }

  /**
   * The app id inside an APK Romora downloaded, read from the file itself, and the SHA-256 of
   * every certificate it is signed with (including earlier keys it rotated from).
   */
  @Command
  fun apkPackage(invoke: Invoke) {
    try {
      val apk = ownApk(invoke.parseArgs(AppApkArgs::class.java).path)
      @Suppress("DEPRECATION")
      val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) PackageManager.GET_SIGNING_CERTIFICATES else PackageManager.GET_SIGNATURES
      val info = archiveInfo(apk, flags)
      @Suppress("DEPRECATION")
      val certs = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        val s = info?.signingInfo
        s?.apkContentsSigners?.toList().orEmpty() + s?.signingCertificateHistory?.toList().orEmpty()
      } else {
        info?.signatures?.toList().orEmpty()
      }
      val digest = java.security.MessageDigest.getInstance("SHA-256")
      val signers = JSArray()
      for (hex in certs.map { c -> digest.digest(c.toByteArray()).joinToString("") { "%02x".format(it) } }.distinct()) signers.put(hex)
      invoke.resolve(JSObject().apply {
        put("package", info?.packageName)
        put("signers", signers)
      })
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not read the APK")
    }
  }

  /**
   * Whether Android would take this APK over the copy of the app installed now, going by who
   * signed them. Left out when the app isn't installed or a signature can't be read.
   */
  @Command
  fun apkReplaces(invoke: Invoke) {
    try {
      val apk = ownApk(invoke.parseArgs(AppApkArgs::class.java).path)
      val archive = archiveInfo(apk, ApkInstall.signatureFlag())
      val installed = archive?.let { installedInfo(it.packageName, ApkInstall.signatureFlag()) }
      val replaces = if (archive != null && installed != null) ApkInstall.signedLike(installed, archive) else null
      invoke.resolve(JSObject().apply { replaces?.let { put("replaces", it) } })
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not compare the APK's signature")
    }
  }

  @Command
  fun patchApk(invoke: Invoke) {
    val input = ownApk(invoke.parseArgs(AppApkArgs::class.java).path)
    Thread {
      try {
        val patched = PatchedApps.patch(activity, input)
        invoke.resolve(JSObject().put("path", patched.absolutePath))
      } catch (e: Exception) {
        invoke.reject(e.message ?: "Could not patch the APK")
      }
    }.start()
  }

  @Command
  fun patchTree(invoke: Invoke) {
    try {
      val tree = PatchedApps.tree(activity, invoke.parseArgs(PackageArgs::class.java).packageName)
      invoke.resolve(JSObject().apply { tree?.let { put("uri", it.toString()) } })
    } catch (e: Exception) { invoke.reject(e.message ?: "Could not reach patched saves") }
  }

  /**
   * Opens Android's install screen, first asking for "Install unknown apps" if needed, and
   * answers once the player has closed it: `installed` is whether Android now has this APK's
   * version of the app or a newer one. Romora also looks at `updated_at` before and after: that
   * tells a declined install of a version the player already had.
   */
  @Command
  fun installApk(invoke: Invoke) {
    try {
      val apk = ownApk(invoke.parseArgs(AppApkArgs::class.java).path)
      if (!ApkInstall.mayInstall(activity)) {
        startActivityForResult(invoke, ApkInstall.permissionIntent(activity), "installPermissionResult")
        return
      }
      startActivityForResult(invoke, ApkInstall.installerIntent(activity, apk), "installResult")
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open the installer")
    }
  }

  @ActivityCallback
  fun installPermissionResult(invoke: Invoke, @Suppress("UNUSED_PARAMETER") result: ActivityResult) {
    // The settings screen always answers "cancelled", so ask Android again.
    if (!ApkInstall.mayInstall(activity)) {
      invoke.reject("Allow Romora to install unknown apps in Android settings, then try again.")
      return
    }
    try {
      val apk = ownApk(invoke.parseArgs(AppApkArgs::class.java).path)
      startActivityForResult(invoke, ApkInstall.installerIntent(activity, apk), "installResult")
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open the installer")
    }
  }

  /** The install screen closed. Its result code isn't trusted: Android itself is asked. */
  @ActivityCallback
  fun installResult(invoke: Invoke, @Suppress("UNUSED_PARAMETER") result: ActivityResult) {
    try {
      val apk = ownApk(invoke.parseArgs(AppApkArgs::class.java).path)
      val archive = archiveInfo(apk, 0)
      val have = archive?.packageName?.let { installedInfo(it) }
      val patched = apk.name.startsWith("patched-")
      val installed = archive != null && have != null && versionCode(have) >= versionCode(archive) &&
        (!patched || PatchedApps.tree(activity, archive.packageName) != null)
      if (patched) apk.delete()
      invoke.resolve(JSObject().apply { put("installed", installed) })
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not check the install")
    }
  }

  @Suppress("DEPRECATION")
  private fun versionCode(info: PackageInfo): Long =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) info.longVersionCode else info.versionCode.toLong()

  @Suppress("DEPRECATION")
  private fun archiveInfo(apk: File, flags: Int): PackageInfo? {
    val pm = activity.packageManager
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      pm.getPackageArchiveInfo(apk.path, PackageManager.PackageInfoFlags.of(flags.toLong()))
    } else {
      pm.getPackageArchiveInfo(apk.path, flags)
    }
  }

  /**
   * Opens Android's screen to uninstall an app and answers once the player has closed it:
   * `removed` is whether Android no longer has the app.
   */
  @Command
  fun uninstallPackage(invoke: Invoke) {
    try {
      val name = invoke.parseArgs(PackageArgs::class.java).packageName
      if (installedInfo(name) == null) {
        invoke.resolve(JSObject().apply { put("removed", true) })
        return
      }
      // With a result asked for, the screen stays until the app is really gone.
      val intent = Intent(Intent.ACTION_DELETE, Uri.parse("package:$name")).putExtra(Intent.EXTRA_RETURN_RESULT, true)
      startActivityForResult(invoke, intent, "uninstallResult")
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open Android's uninstall screen")
    }
  }

  /** The uninstall screen closed. Its result code isn't trusted: Android itself is asked. */
  @ActivityCallback
  fun uninstallResult(invoke: Invoke, @Suppress("UNUSED_PARAMETER") result: ActivityResult) {
    val name = invoke.parseArgs(PackageArgs::class.java).packageName
    invoke.resolve(JSObject().apply { put("removed", installedInfo(name) == null) })
  }

  @Suppress("DEPRECATION")
  private fun installedInfo(name: String, flags: Int = 0): PackageInfo? =
    try {
      val pm = activity.packageManager
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        pm.getPackageInfo(name, PackageManager.PackageInfoFlags.of(flags.toLong()))
      } else {
        pm.getPackageInfo(name, flags)
      }
    } catch (e: PackageManager.NameNotFoundException) {
      null
    }

  /** Only an APK inside Romora's own app storage, where its download queue puts them. */
  private fun ownApk(path: String): File {
    val file = File(path).canonicalFile
    val roots = listOfNotNull(activity.dataDir, activity.filesDir, activity.cacheDir, activity.getExternalFilesDir(null))
      .map { it.canonicalFile }
    if (!file.name.endsWith(".apk", ignoreCase = true) || !file.isFile || roots.none { file.startsWith(it) }) {
      throw IllegalArgumentException("Not an APK that Romora downloaded")
    }
    return file
  }
}
