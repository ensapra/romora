package dev.romora.app

import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.Settings
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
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

  /** The asked-for packages that are installed, each with its version name. */
  @Command
  fun installedPackages(invoke: Invoke) {
    val asked = invoke.parseArgs(PackagesArgs::class.java).packages
    val found = JSArray()
    for (name in asked) {
      val version = installedVersion(name) ?: continue
      found.put(JSObject().apply {
        put("package", name)
        put("version", version)
      })
    }
    invoke.resolve(JSObject().apply { put("installed", found) })
  }

  /**
   * The special permissions Romora asks for in its welcome flow: "Install unknown apps" (for
   * emulators and its own updates) and "All files access" (games and saves shared with emulators).
   */
  @Command
  fun permissions(invoke: Invoke) {
    invoke.resolve(JSObject().apply {
      put("install_apps", ApkInstall.mayInstall(activity))
      put("all_files", allFiles())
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
      val pm = activity.packageManager
      @Suppress("DEPRECATION")
      val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) PackageManager.GET_SIGNING_CERTIFICATES else PackageManager.GET_SIGNATURES
      @Suppress("DEPRECATION")
      val info = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        pm.getPackageArchiveInfo(apk.path, PackageManager.PackageInfoFlags.of(flags.toLong()))
      } else {
        pm.getPackageArchiveInfo(apk.path, flags)
      }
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

  /** Opens Android's install screen, first asking for "Install unknown apps" if needed. */
  @Command
  fun installApk(invoke: Invoke) {
    try {
      val apk = ownApk(invoke.parseArgs(AppApkArgs::class.java).path)
      if (!ApkInstall.mayInstall(activity)) {
        startActivityForResult(invoke, ApkInstall.permissionIntent(activity), "installPermissionResult")
        return
      }
      ApkInstall.openInstaller(activity, apk)
      invoke.resolve()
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
      ApkInstall.openInstaller(activity, ownApk(invoke.parseArgs(AppApkArgs::class.java).path))
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open the installer")
    }
  }

  /** Opens Android's screen to uninstall an app; the player confirms it there. */
  @Command
  fun uninstallPackage(invoke: Invoke) {
    try {
      val name = invoke.parseArgs(PackageArgs::class.java).packageName
      if (installedVersion(name) == null) {
        invoke.resolve()
        return
      }
      val intent = Intent(Intent.ACTION_DELETE, Uri.parse("package:$name")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      activity.startActivity(intent)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open Android's uninstall screen")
    }
  }

  @Suppress("DEPRECATION")
  private fun installedVersion(name: String): String? =
    try {
      val pm = activity.packageManager
      val info = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        pm.getPackageInfo(name, PackageManager.PackageInfoFlags.of(0))
      } else {
        pm.getPackageInfo(name, 0)
      }
      info.versionName ?: ""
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
