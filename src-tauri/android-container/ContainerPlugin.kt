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
import com.ensapra.whitebox.WhiteBoxCore
import com.ensapra.whitebox.core.env.BEnvironment
import com.ensapra.whitebox.utils.compat.PackageParserCompat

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

@InvokeArg
class ContainerSwitchArgs {
  var on: Boolean = false
  var restart: Boolean = false
}

/**
 * EXPERIMENTAL app container, for src/platform/container.rs: installs downloaded APKs into the
 * app container (never into Android), starts them there, and says where their folders are.
 * Everything runs as virtual user 0. While the player hasn't switched the container on, the
 * engine isn't running and every command but `setEnabled` answers as if the container is empty.
 */
@TauriPlugin
class ContainerPlugin(private val activity: Activity) : Plugin(activity) {
  private val user = 0

  init {
    if (ContainerSwitch.running) ContainerTaskService.start(activity)
  }

  /** Rejects and returns false when the engine isn't running in this process. */
  private fun ready(invoke: Invoke): Boolean {
    if (ContainerSwitch.running) return true
    invoke.reject("The app container is off")
    return false
  }

  /**
   * Turns the engine on or off for the next start. With restart, Romora restarts right away when
   * the switch changed, so the player doesn't have to.
   */
  @Command
  fun setEnabled(invoke: Invoke) {
    val a = invoke.parseArgs(ContainerSwitchArgs::class.java)
    val changed = try {
      ContainerSwitch.set(activity, a.on)
    } catch (e: Throwable) {
      invoke.reject(e.message ?: "Could not save the app container switch")
      return
    }
    invoke.resolve(JSObject().apply { put("running", ContainerSwitch.running) })
    if (changed && a.restart && ContainerSwitch.running != a.on) {
      activity.runOnUiThread {
        val launch = activity.packageManager.getLaunchIntentForPackage(activity.packageName) ?: return@runOnUiThread
        activity.startActivity(Intent.makeRestartActivityTask(launch.component))
        Runtime.getRuntime().exit(0)
      }
    }
  }

  @Command
  fun info(invoke: Invoke) {
    invoke.resolve(JSObject().apply {
      put("storage", BEnvironment.getExternalUserDir(user).absolutePath)
      put("data", BEnvironment.getUserDir(user).absolutePath)
    })
  }

  @Command
  fun install(invoke: Invoke) {
    if (!ready(invoke)) return
    val path = invoke.parseArgs(ContainerApkArgs::class.java).path
    try {
      val result = WhiteBoxCore.get().installPackageAsUser(File(path), user)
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
    if (!ContainerSwitch.running) {
      invoke.resolve(JSObject().apply { put("installed", list) })
      return
    }
    try {
      for (p in WhiteBoxCore.get().getInstalledPackages(0, user)) {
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
    if (!ready(invoke)) return
    val pkg = invoke.parseArgs(ContainerPackageArgs::class.java).packageName
    try {
      WhiteBoxCore.get().uninstallPackageAsUser(pkg, user)
      invoke.resolve()
    } catch (e: Throwable) {
      invoke.reject(e.message ?: "Could not remove the app")
    }
  }

  /** Whether any process of an app in the container is alive, so Romora knows it closed. */
  @Command
  fun running(invoke: Invoke) {
    if (!ready(invoke)) return
    val pkg = invoke.parseArgs(ContainerPackageArgs::class.java).packageName
    val alive = try {
      WhiteBoxCore.getBActivityManager().getRunningAppProcesses(pkg, user)?.mAppProcessInfoList?.isNotEmpty() == true
    } catch (e: Throwable) {
      true // Unknown: treat it as still open, so saves aren't read mid-game.
    }
    invoke.resolve(JSObject().apply { put("running", alive) })
  }

  /**
   * EXPERIMENTAL: this app's recent log (container apps run as this app, so their lines are in
   * it). Romora writes it into its own log a while after a launch, so "Report a bug" carries why
   * a contained app didn't start. Webview lines are left out.
   */
  @Command
  fun log(invoke: Invoke) {
    val lines = try {
      val proc = Runtime.getRuntime().exec(arrayOf("logcat", "-d", "-v", "time", "-t", "4000", "*:I"))
      proc.inputStream.bufferedReader().readLines()
        .filterNot { it.contains("chromium") || it.contains("Tauri/Console") || it.contains("cr_") }
        .takeLast(250)
    } catch (e: Throwable) {
      listOf("Could not read the log: ${e.message}")
    }
    invoke.resolve(JSObject().apply { put("text", lines.joinToString("\n")) })
  }

  @Command
  fun dataDir(invoke: Invoke) {
    val pkg = invoke.parseArgs(ContainerPackageArgs::class.java).packageName
    invoke.resolve(JSObject().apply { put("path", BEnvironment.getDataDir(pkg, user).absolutePath) })
  }

  /** Starts an app inside the container with the same intent Romora would give Android. */
  @Command
  fun start(invoke: Invoke) {
    if (!ready(invoke)) return
    val a = invoke.parseArgs(ContainerIntentArgs::class.java)
    try {
      ContainerLaunch.start(a.packageName, a.action, a.activity, a.data, a.extras)
      invoke.resolve()
    } catch (e: Throwable) {
      invoke.reject(e.message ?: "Could not start ${a.packageName} in the app container")
    }
  }
}

/** Builds the intent for an app in the container and starts it; shared with ContainerTestReceiver. */
object ContainerLaunch {
  fun start(packageName: String, action: String, activity: String?, data: String?, extras: Map<String, String>) {
    val user = 0
    val intent = Intent(action)
    data?.let { intent.data = Uri.parse(it) }
    if (activity != null) {
      val full = if (activity.startsWith(".")) packageName + activity else activity
      intent.setClassName(packageName, full)
    } else if (action == Intent.ACTION_MAIN) {
      val launch = WhiteBoxCore.getBPackageManager().getLaunchIntentForPackage(packageName, user)
        ?: throw IllegalStateException("$packageName has no start screen")
      intent.component = launch.component
      intent.addCategory(Intent.CATEGORY_LAUNCHER)
    } else {
      intent.setPackage(packageName)
      // An app with no screen for this action (a port that picks its game itself) would leave
      // the engine's splash up forever: open its start screen instead, with the same data.
      val type = intent.data?.let { runCatching { WhiteBoxCore.getContext().contentResolver.getType(it) }.getOrNull() }
      val pm = WhiteBoxCore.getBPackageManager()
      if (pm.queryIntentActivities(intent, 0, type, user).isNullOrEmpty()) {
        val launch = pm.getLaunchIntentForPackage(packageName, user)
          ?: throw IllegalStateException("$packageName has no start screen")
        android.util.Log.i("RomoraContainer", "$packageName has no $action screen; opening its start screen")
        intent.component = launch.component
      }
    }
    for ((k, v) in extras) intent.putExtra(k, v)
    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
    WhiteBoxCore.get().startActivity(intent, user)
  }
}
