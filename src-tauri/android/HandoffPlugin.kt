package dev.romora.app

import android.app.Activity
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.net.Uri
import androidx.activity.result.ActivityResult
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.util.concurrent.ConcurrentHashMap

@InvokeArg
class HandoffPackageArgs {
  lateinit var packageName: String
}

@InvokeArg
class HandoffLaunchArgs {
  lateinit var packageName: String
  var args: Array<String> = arrayOf()
  var rom: String? = null
  var closeNotice: Boolean = false
}

@InvokeArg
class HandoffCommandArgs {
  lateinit var packageName: String
  var args: Array<String> = arrayOf()
  var file: String? = null
  var write: Boolean = false
  var rom: String? = null
}

/**
 * Handoff (https://github.com/ensapra/handoff) on Android, for src/handoff/android.rs: reads an
 * installed app's assets/handoff.json, starts it, and sends it commands. A command goes to the
 * app's handoff.action.COMMAND activity with startActivityForResult, so the game knows who asks
 * and the player allows Romora once; the one file it needs is shared as a content:// link that
 * Android withdraws when the game's activity finishes.
 *
 * Games with "close_notice" get a handoff_closed PendingIntent at launch and send it once when
 * the player closes them; Romora notes the package here and Rust asks for it (closed), so saves
 * sync right away instead of after the quiet wait. The PendingIntent is immutable and only
 * reaches Romora's own unexported receiver.
 */
@TauriPlugin
class HandoffPlugin(private val activity: Activity) : Plugin(activity) {

  companion object {
    private const val CLOSED = "dev.romora.app.HANDOFF_CLOSED"
    private val closedPackages: MutableSet<String> = ConcurrentHashMap.newKeySet()
  }

  init {
    val receiver = object : BroadcastReceiver() {
      override fun onReceive(context: Context, intent: Intent) {
        intent.getStringExtra("package")?.let { closedPackages.add(it) }
      }
    }
    ContextCompat.registerReceiver(activity.applicationContext, receiver, IntentFilter(CLOSED), ContextCompat.RECEIVER_NOT_EXPORTED)
  }

  /** Whether the game sent its close notice since it was started (answered once). */
  @Command
  fun closed(invoke: Invoke) {
    val pkg = invoke.parseArgs(HandoffPackageArgs::class.java).packageName
    invoke.resolve(JSObject().apply { put("closed", closedPackages.remove(pkg)) })
  }

  private fun uriOf(path: String): Uri =
    FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", File(path))

  /** The app's handoff.json (at most 256 KiB), or nothing when it ships none. */
  @Command
  fun manifest(invoke: Invoke) {
    val pkg = invoke.parseArgs(HandoffPackageArgs::class.java).packageName
    val json = try {
      activity.packageManager.getResourcesForApplication(pkg).assets.open("handoff.json").use { input ->
        val bytes = input.readNBytesCompat(256 * 1024 + 1)
        if (bytes.size > 256 * 1024) null else String(bytes, Charsets.UTF_8)
      }
    } catch (e: Exception) {
      null
    }
    invoke.resolve(JSObject().apply { json?.let { put("json", it) } })
  }

  /** Starts the game: with a game file, ACTION_VIEW on it (read access granted); else its launcher activity. */
  @Command
  fun launch(invoke: Invoke) {
    try {
      val a = invoke.parseArgs(HandoffLaunchArgs::class.java)
      val intent = if (a.rom != null) {
        Intent(Intent.ACTION_VIEW).setPackage(a.packageName).setData(uriOf(a.rom!!))
          .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
      } else {
        activity.packageManager.getLaunchIntentForPackage(a.packageName)
          ?: throw IllegalStateException("${a.packageName} has nothing to open")
      }
      intent.putExtra("args", a.args).putExtra("HANDOFF", true)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
      closedPackages.remove(a.packageName)
      if (a.closeNotice) {
        val notice = Intent(CLOSED).setPackage(activity.packageName).putExtra("package", a.packageName)
        intent.putExtra("handoff_closed", PendingIntent.getBroadcast(activity, a.packageName.hashCode(), notice,
          PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT))
      }
      SecondScreen.startGame(activity, intent)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open the game")
    }
  }

  /** Runs one command and answers its result code and extras. */
  @Command
  fun command(invoke: Invoke) {
    val a = invoke.parseArgs(HandoffCommandArgs::class.java)
    try {
      val intent = Intent("handoff.action.COMMAND").setPackage(a.packageName).putExtra("args", a.args)
      a.file?.let { path ->
        if (a.write) File(path).apply { parentFile?.mkdirs(); if (!exists()) createNewFile() }
        intent.setDataAndType(uriOf(path), if (a.write || path.endsWith(".zip")) "application/zip" else "application/octet-stream")
        intent.addFlags(if (a.write) Intent.FLAG_GRANT_WRITE_URI_PERMISSION else Intent.FLAG_GRANT_READ_URI_PERMISSION)
      }
      a.rom?.let { path ->
        // Read access to the game file only, never write.
        val uri = uriOf(path)
        activity.grantUriPermission(a.packageName, uri, Intent.FLAG_GRANT_READ_URI_PERMISSION)
        intent.putExtra("rom", uri)
      }
      startActivityForResult(invoke, intent, "commandResult")
    } catch (e: ActivityNotFoundException) {
      // RESULT_FIRST_USER + 3: this build doesn't answer Handoff commands.
      invoke.resolve(JSObject().apply { put("code", Activity.RESULT_FIRST_USER + 3); put("error", "It doesn't answer Handoff commands") })
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not send the command")
    }
  }

  @ActivityCallback
  fun commandResult(invoke: Invoke, result: ActivityResult) {
    // The game file's read grant stays: revoking it would also cut off a game still open in the background.
    val data = result.data
    invoke.resolve(JSObject().apply {
      put("code", result.resultCode)
      data?.getStringExtra("info")?.let { put("info", it) }
      data?.getStringExtra("error")?.let { put("error", it) }
      put("missing", JSArray().apply { data?.getStringArrayExtra("missing")?.forEach { put(it) } })
    })
  }

  private fun java.io.InputStream.readNBytesCompat(limit: Int): ByteArray {
    val out = java.io.ByteArrayOutputStream()
    val buf = ByteArray(16 * 1024)
    while (out.size() < limit) {
      val n = read(buf, 0, minOf(buf.size, limit - out.size()))
      if (n < 0) break
      out.write(buf, 0, n)
    }
    return out.toByteArray()
  }
}
