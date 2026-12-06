package dev.romora.app

import android.app.Activity
import android.content.Intent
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

  fun openInstaller(activity: Activity, apk: File) {
    val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", apk)
    val intent = Intent(Intent.ACTION_VIEW).apply {
      setDataAndType(uri, "application/vnd.android.package-archive")
      addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    activity.startActivity(intent)
  }
}
