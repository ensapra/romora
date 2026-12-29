package dev.romora.app

import android.app.Activity
import android.os.Build
import android.view.ViewTreeObserver
import android.view.WindowManager
import android.webkit.WebView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import app.tauri.annotation.Command
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

/**
 * Romora has the whole screen: the status and navigation bars are hidden, and a swipe from the edge
 * shows them for a moment. What still takes space is a display cutout, and the bars where Android
 * keeps them, as in a split screen (see src/system_insets.rs). Romora draws edge to edge, but Android's WebView reports env(safe-area-inset-*) as 0, so
 * the UI asks for the real insets here and is told again whenever they change (rotation,
 * the bars going away). Values are CSS pixels.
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
    activity.runOnUiThread {
      useCutout()
      hideBars()
      // Android brings the bars back with another window, such as a dialog or the keyboard.
      webView.viewTreeObserver.addOnWindowFocusChangeListener(ViewTreeObserver.OnWindowFocusChangeListener { focused -> if (focused) hideBars() })
    }
  }

  private fun hideBars() {
    WindowCompat.getInsetsController(activity.window, activity.window.decorView).apply {
      systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
      hide(WindowInsetsCompat.Type.systemBars())
    }
  }

  /** Without the bars, Android would leave the strip beside a camera hole black. */
  private fun useCutout() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P) return
    activity.window.attributes = activity.window.attributes.apply {
      layoutInDisplayCutoutMode =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
        else WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
    }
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
