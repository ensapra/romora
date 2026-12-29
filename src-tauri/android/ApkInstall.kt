package dev.romora.app

import android.app.Activity
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import java.io.File

/**
 * Opening Android's install screen for an APK Romora downloaded, shared by Romora's own updates
 * (AppUpdatePlugin) and emulator installs (AndroidAppsPlugin). The player confirms each install.
 */
object ApkInstall {
  /** Whether Android lets Romora open its install screen ("Install unknown apps"). */
  fun mayInstall(activity: Activity): Boolean =
    Build.VERSION.SDK_INT < Build.VERSION_CODES.O || activity.packageManager.canRequestPackageInstalls()

  /** The settings screen where the player allows Romora to install apps. */
  fun permissionIntent(activity: Activity): Intent =
    Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${activity.packageName}"))

  /** Android's install screen for `apk`. Started for a result, it reports back when it closes. */
  fun installerIntent(activity: Activity, apk: File): Intent {
    val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", apk)
    return Intent(Intent.ACTION_VIEW).apply {
      setDataAndType(uri, "application/vnd.android.package-archive")
      addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      putExtra(Intent.EXTRA_RETURN_RESULT, true)
    }
  }

  fun openInstaller(activity: Activity, apk: File) {
    activity.startActivity(installerIntent(activity, apk).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
  }

  @Suppress("DEPRECATION")
  fun signatureFlag(): Int =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) PackageManager.GET_SIGNING_CERTIFICATES else PackageManager.GET_SIGNATURES

  /**
   * True when Android will accept `update` over `installed`: the installed signer is among the
   * update's signers or their rotation history. Null when either signature can't be read.
   */
  @Suppress("DEPRECATION")
  fun signedLike(installed: PackageInfo, update: PackageInfo): Boolean? {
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
