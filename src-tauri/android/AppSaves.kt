package dev.romora.app

import android.content.Context
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.Drawable
import android.os.Build
import android.os.Environment
import android.provider.DocumentsContract
import android.util.Base64
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import org.json.JSONArray
import org.json.JSONObject

/**
 * What save sync asks of Android, for src/launcher/android.rs (Rust calls [call] through JNI).
 * Everything here works with the app's own context, so it is the same with Romora open and in the
 * background check (SaveCheck.kt), where there is no activity and no Tauri plugin.
 */
object AppSaves {
  /** Answers `{"ok": value}` or `{"error": reason}`. */
  @JvmStatic
  fun call(context: Context, name: String, args: String): String {
    val a = JSONObject(args)
    return try {
      val value: Any? = when (name) {
        "managedRoot" -> managedRoot(context)
        "sharedStorage" -> if (allFiles(context)) Environment.getExternalStorageDirectory().absolutePath else null
        "providerAccess" -> providerAccess(context, a.getString("authority"))
        "mirrorProvider" -> AppFolders(context).mirror(
          a.getString("tree_uri"), a.getString("subpath"), a.getString("local"), a.getString("direction"), strings(a.getJSONArray("remove")))
        "patchTree" -> PatchedApps.tree(context, a.getString("package"))?.toString()
        "handoffManifest" -> handoffManifest(context, a.getString("package"))
        "installedPackages" -> installedPackages(context, strings(a.getJSONArray("packages")))
        else -> throw IllegalArgumentException("Unknown call $name")
      }
      JSONObject().put("ok", value ?: JSONObject.NULL).toString()
    } catch (e: Exception) {
      JSONObject().put("error", AppFolders(context).accessError(e)).toString()
    }
  }

  private fun strings(list: JSONArray): List<String> = (0 until list.length()).map { list.getString(it) }

  private fun managedRoot(context: Context): String {
    val root = File(context.filesDir, "romora-imports").canonicalFile
    if (!root.exists() && !root.mkdirs()) throw IOException("Could not create Romora's private import folder")
    return root.absolutePath
  }

  /** Whether Romora may use shared storage ("All files access"). */
  fun allFiles(context: Context): Boolean =
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      Environment.isExternalStorageManager()
    } else {
      context.checkSelfPermission(android.Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED
    }

  /** The folder grant Romora holds for another app's shared folder (its DocumentsProvider), if any. */
  private fun providerAccess(context: Context, authority: String): String? =
    context.contentResolver.persistedUriPermissions.firstOrNull { p ->
      p.isReadPermission && p.isWritePermission && p.uri.authority == authority && DocumentsContract.isTreeUri(p.uri)
    }?.uri?.toString()

  /** The app's handoff.json (at most 256 KiB), or null when it ships none. */
  private fun handoffManifest(context: Context, pkg: String): String? =
    try {
      context.packageManager.getResourcesForApplication(pkg).assets.open("handoff.json").use { input ->
        val out = ByteArrayOutputStream()
        val buf = ByteArray(16 * 1024)
        while (out.size() <= 256 * 1024) {
          val n = input.read(buf)
          if (n < 0) break
          out.write(buf, 0, n)
        }
        if (out.size() > 256 * 1024) null else String(out.toByteArray(), Charsets.UTF_8)
      }
    } catch (e: Exception) {
      null
    }

  /** The asked-for packages that are installed, each with its version name, install times and app icon. */
  private fun installedPackages(context: Context, asked: List<String>): JSONArray {
    val found = JSONArray()
    for (name in asked) {
      val info = installedInfo(context, name) ?: continue
      found.put(JSONObject().apply {
        put("package", name)
        put("version", info.versionName ?: "")
        put("installed_at", info.firstInstallTime)
        put("updated_at", info.lastUpdateTime)
        AppIcons.cached(name, info.lastUpdateTime) { context.packageManager.getApplicationIcon(name) }?.let { put("icon", it) }
      })
    }
    return found
  }

  @Suppress("DEPRECATION")
  fun installedInfo(context: Context, name: String, flags: Int = 0): PackageInfo? =
    try {
      val pm = context.packageManager
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        pm.getPackageInfo(name, PackageManager.PackageInfoFlags.of(flags.toLong()))
      } else {
        pm.getPackageInfo(name, flags)
      }
    } catch (e: PackageManager.NameNotFoundException) {
      null
    }
}

/** App icons as small PNG data URLs, as Android shows them. */
object AppIcons {
  private class Icon(val changed: Long, val url: String?)

  /** Icons already drawn, by package (or APK) and the time it was last changed. */
  private val icons = ConcurrentHashMap<String, Icon>()

  fun cached(key: String, changed: Long, load: () -> Drawable?): String? {
    icons[key]?.takeIf { it.changed == changed }?.let { return it.url }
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
    icons[key] = Icon(changed, url)
    return url
  }
}
