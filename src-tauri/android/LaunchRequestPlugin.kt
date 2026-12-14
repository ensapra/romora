package dev.romora.app

import android.app.Activity
import android.content.Intent
import android.webkit.WebView
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

/**
 * Game shortcuts on Android (see src/shortcuts.rs): a front end such as iiSU, ES-DE or Daijishō
 * opens a `<Game>.romora` file with Romora (ACTION_VIEW with the file's content:// link), or a
 * `romora://play/<game id>` link. This keeps the newest one until Rust asks for it (`take`) and
 * tells the page when Romora was already open. Only the first 4 KiB of a file are read: a
 * shortcut is one line.
 */
@TauriPlugin
class LaunchRequestPlugin(private val activity: Activity) : Plugin(activity) {
  private var webView: WebView? = null

  @Volatile
  private var pending: String? = null

  override fun load(webView: WebView) {
    super.load(webView)
    this.webView = webView
    remember(activity.intent)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    if (remember(intent)) {
      webView?.post { webView?.evaluateJavascript("window.dispatchEvent(new Event('romora-launch-request'))", null) }
    }
  }

  /** Notes what the intent asks to play; true when it asks for anything. */
  private fun remember(intent: Intent?): Boolean {
    if (intent?.action != Intent.ACTION_VIEW) return false
    val uri = intent.data ?: return false
    val text = when (uri.scheme) {
      "romora" -> uri.toString()
      "content", "file" -> try {
        activity.contentResolver.openInputStream(uri)?.use { input ->
          val buffer = ByteArray(4096)
          val n = input.read(buffer)
          if (n > 0) String(buffer, 0, n, Charsets.UTF_8) else null
        }
      } catch (e: Exception) {
        null
      }
      else -> null
    } ?: return false
    pending = text
    // Handled: a later return to Romora (or a rotation) doesn't start the game again.
    activity.intent = Intent(Intent.ACTION_MAIN)
    return true
  }

  @Command
  fun take(invoke: Invoke) {
    val text = pending
    pending = null
    invoke.resolve(JSObject().apply { text?.let { put("text", it) } })
  }
}
