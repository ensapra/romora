package dev.romora.app

import android.app.Activity
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.result.ActivityResult
import androidx.core.content.FileProvider
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class ApkArgs {
  lateinit var path: String
}

/**
 * Romora's own Android updates (see src/apk_update.rs). Rust downloads and checksums the APK
 * into the cache; this checks who signed it and opens Android's install screen for it.
 */
@TauriPlugin
class AppUpdatePlugin(private val activity: Activity) : Plugin(activity) {

  /** Is the APK Romora, signed with the key of the installed Romora? */
  @Command
  fun checkApk(invoke: Invoke) {
    try {
      val apk = updateFile(invoke.parseArgs(ApkArgs::class.java).path)
      val pm = activity.packageManager
      val archive = archiveInfo(pm, apk) ?: throw IllegalArgumentException("Android can't read the downloaded update")
      val result = JSObject()
      result.put("samePackage", archive.packageName == activity.packageName)
      val installed = installedInfo(pm)
      val sameSigner = signedLike(installed, archive)
      if (sameSigner != null) result.put("sameSigner", sameSigner)
      invoke.resolve(result)
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not check the update")
    }
  }

  /** Opens Android's install screen, first asking for "Install unknown apps" if needed. */
  @Command
  fun installApk(invoke: Invoke) {
    try {
      val apk = updateFile(invoke.parseArgs(ApkArgs::class.java).path)
      if (!mayInstall()) {
        val intent = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${activity.packageName}"))
        startActivityForResult(invoke, intent, "installPermissionResult")
        return
      }
      openInstaller(apk)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open the installer")
    }
  }

  @ActivityCallback
  fun installPermissionResult(invoke: Invoke, @Suppress("UNUSED_PARAMETER") result: ActivityResult) {
    // The settings screen always answers "cancelled", so ask Android again.
    if (!mayInstall()) {
      invoke.reject("Allow Romora to install unknown apps in Android settings to update it.")
      return
    }
    try {
      openInstaller(updateFile(invoke.parseArgs(ApkArgs::class.java).path))
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open the installer")
    }
  }

  private fun mayInstall(): Boolean =
    Build.VERSION.SDK_INT < Build.VERSION_CODES.O || activity.packageManager.canRequestPackageInstalls()

  private fun openInstaller(apk: File) {
    val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", apk)
    val intent = Intent(Intent.ACTION_VIEW).apply {
      setDataAndType(uri, "application/vnd.android.package-archive")
      addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    activity.startActivity(intent)
  }

  /** Only APKs that Romora itself put in its cache's updates folder. */
  private fun updateFile(path: String): File {
    val updates = File(activity.cacheDir, "updates").canonicalFile
    val file = File(path).canonicalFile
    if (file.parentFile != updates || !file.name.endsWith(".apk") || !file.isFile) {
      throw IllegalArgumentException("Not a downloaded Romora update")
    }
    return file
  }

  @Suppress("DEPRECATION")
  private fun signatureFlag(): Int =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) PackageManager.GET_SIGNING_CERTIFICATES else PackageManager.GET_SIGNATURES

  @Suppress("DEPRECATION")
  private fun archiveInfo(pm: PackageManager, apk: File): PackageInfo? =
    pm.getPackageArchiveInfo(apk.path, signatureFlag())

  @Suppress("DEPRECATION")
  private fun installedInfo(pm: PackageManager): PackageInfo =
    pm.getPackageInfo(activity.packageName, signatureFlag())

  /**
   * True when Android will accept `update` over `installed`: the installed signer is among the
   * update's signers or their rotation history. Null when either signature can't be read.
   */
  @Suppress("DEPRECATION")
  private fun signedLike(installed: PackageInfo, update: PackageInfo): Boolean? {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
      val current = installed.signingInfo?.apkContentsSigners?.toSet() ?: return null
      val info = update.signingInfo ?: return null
      val accepted = (info.apkContentsSigners?.toList().orEmpty() + info.signingCertificateHistory?.toList().orEmpty()).toSet()
      if (current.isEmpty() || accepted.isEmpty()) return null
      return accepted.containsAll(current)
    }
    val current = installed.signatures?.toSet() ?: return null
    val next = update.signatures?.toSet() ?: return null
    if (current.isEmpty() || next.isEmpty()) return null
    return current == next
  }
}
