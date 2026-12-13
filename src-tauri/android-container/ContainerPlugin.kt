package dev.romora.app

import android.app.Activity
import android.content.Intent
import android.net.Uri
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import top.niunaijun.blackbox.BlackBoxCore
import top.niunaijun.blackbox.core.env.BEnvironment
import top.niunaijun.blackbox.utils.compat.PackageParserCompat

@InvokeArg
class ContainerApkArgs {
  lateinit var path: String
}

@InvokeArg
class ContainerPackageArgs {
  lateinit var packageName: String
}

@InvokeArg
class ContainerIntentArgs {
  lateinit var packageName: String
  lateinit var action: String
  var activity: String? = null
  var data: String? = null
  var extras: Map<String, String> = emptyMap()
}

/**
 * EXPERIMENTAL container build only, for src/platform/container.rs: installs downloaded APKs
 * into the app container (never into Android), starts them there, and says where their folders
 * are. Everything runs as virtual user 0. Normal builds don't have this class, and Rust treats
 * the container as unavailable.
 */
@TauriPlugin
class ContainerPlugin(private val activity: Activity) : Plugin(activity) {
  private val user = 0

  @Command
  fun info(invoke: Invoke) {
    invoke.resolve(JSObject().apply {
      put("storage", BEnvironment.getExternalUserDir(user).absolutePath)
      put("data", BEnvironment.getUserDir(user).absolutePath)
    })
  }

  @Command
  fun install(invoke: Invoke) {
    val path = invoke.parseArgs(ContainerApkArgs::class.java).path
    try {
      val result = BlackBoxCore.get().installPackageAsUser(File(path), user)
      if (result.success && !result.packageName.isNullOrEmpty()) {
        invoke.resolve(JSObject().apply { put("package", result.packageName) })
      } else {
        invoke.reject((result.msg ?: "The app container refused the app") + diagnose(path))
      }
    } catch (e: Throwable) {
      invoke.reject(e.message ?: "The app container refused the app")
    }
  }

  /**
   * EXPERIMENTAL diagnostics: the engine swallows why it couldn't read an APK. Parse it here the
   * same way to get the real exception, and add the engine's last errors from this app's own log
   * (Android only shows an app its own lines), so the player can send us the reason.
   */
  private fun diagnose(path: String): String {
    val out = StringBuilder("\n\nAndroid ${android.os.Build.VERSION.RELEASE} (API ${android.os.Build.VERSION.SDK_INT})")
    try {
      val file = File(path)
      val parser = PackageParserCompat.createParser(file)
      PackageParserCompat.parsePackage(parser, file, 0)
      out.append("\nParse here: OK")
    } catch (t: Throwable) {
      var e: Throwable? = t
      var depth = 0
      while (e != null && depth < 4) {
        out.append("\nParse here: ${e.javaClass.name}: ${e.message}")
        e.stackTrace.firstOrNull()?.let { out.append(" at $it") }
        e = e.cause
        depth++
      }
    }
    try {
      val proc = Runtime.getRuntime().exec(arrayOf("logcat", "-d", "-v", "brief", "-t", "600"))
      val lines = proc.inputStream.bufferedReader().readLines()
        .filter { it.contains("Exception") || it.contains("Error") || it.contains("\tat ") || it.contains("Caused by") }
        .takeLast(12)
      if (lines.isNotEmpty()) out.append("\nLog:\n").append(lines.joinToString("\n"))
    } catch (_: Throwable) {
    }
    return out.toString()
  }

  @Command
  fun packages(invoke: Invoke) {
    val list = JSArray()
    try {
      for (p in BlackBoxCore.get().getInstalledPackages(0, user)) {
        list.put(JSObject().apply {
          put("package", p.packageName)
          put("version", p.versionName ?: "")
        })
      }
    } catch (e: Throwable) {
      invoke.reject(e.message ?: "Could not list the container's apps")
      return
    }
    invoke.resolve(JSObject().apply { put("installed", list) })
  }

  @Command
  fun uninstall(invoke: Invoke) {
    val pkg = invoke.parseArgs(ContainerPackageArgs::class.java).packageName
    try {
      BlackBoxCore.get().uninstallPackageAsUser(pkg, user)
      invoke.resolve()
    } catch (e: Throwable) {
      invoke.reject(e.message ?: "Could not remove the app")
    }
  }

  @Command
  fun dataDir(invoke: Invoke) {
    val pkg = invoke.parseArgs(ContainerPackageArgs::class.java).packageName
    invoke.resolve(JSObject().apply { put("path", BEnvironment.getDataDir(pkg, user).absolutePath) })
  }

  /** Starts an app inside the container with the same intent Romora would give Android. */
  @Command
  fun start(invoke: Invoke) {
    val a = invoke.parseArgs(ContainerIntentArgs::class.java)
    try {
      val intent = Intent(a.action)
      a.data?.let { intent.data = Uri.parse(it) }
      val activityName = a.activity
      if (activityName != null) {
        val full = if (activityName.startsWith(".")) a.packageName + activityName else activityName
        intent.setClassName(a.packageName, full)
      } else if (a.action == Intent.ACTION_MAIN) {
        val launch = BlackBoxCore.getBPackageManager().getLaunchIntentForPackage(a.packageName, user)
          ?: throw IllegalStateException("${a.packageName} has no start screen")
        intent.component = launch.component
        intent.addCategory(Intent.CATEGORY_LAUNCHER)
      } else {
        intent.setPackage(a.packageName)
      }
      for ((k, v) in a.extras) intent.putExtra(k, v)
      intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
      BlackBoxCore.get().startActivity(intent, user)
      invoke.resolve()
    } catch (e: Throwable) {
      invoke.reject(e.message ?: "Could not start ${a.packageName} in the app container")
    }
  }
}
