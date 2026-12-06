package dev.romora.app

import android.app.Activity
import android.webkit.WebView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

/**
 * The space the status bar, display cutout and navigation bar take (see src/system_insets.rs).
 * Romora draws edge to edge, but Android's WebView reports env(safe-area-inset-*) as 0, so
 * the UI asks for the real insets here and is told again whenever they change (rotation,
 * switching between gesture and button navigation). Values are CSS pixels.
 */
@TauriPlugin
class SystemInsetsPlugin(private val activity: Activity) : Plugin(activity) {
  private var webView: WebView? = null

  override fun load(webView: WebView) {
    super.load(webView)
    this.webView = webView
    ViewCompat.setOnApplyWindowInsetsListener(webView) { view, insets ->
      val json = toJs(insets).toString()
      view.post { (view as WebView).evaluateJavascript("window.dispatchEvent(new CustomEvent('romora-insets', { detail: $json }))", null) }
      ViewCompat.onApplyWindowInsets(view, insets)
    }
    ViewCompat.requestApplyInsets(webView)
  }

  @Command
  fun insets(invoke: Invoke) {
    activity.runOnUiThread {
      val view = webView ?: activity.window.decorView
      val insets = ViewCompat.getRootWindowInsets(view)
      if (insets == null) invoke.resolve(JSObject()) else invoke.resolve(toJs(insets))
    }
  }

  private fun toJs(insets: WindowInsetsCompat): JSObject {
    val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
    val density = activity.resources.displayMetrics.density
    val result = JSObject()
    result.put("top", bars.top / density)
    result.put("right", bars.right / density)
    result.put("bottom", bars.bottom / density)
    result.put("left", bars.left / density)
    return result
  }
}
