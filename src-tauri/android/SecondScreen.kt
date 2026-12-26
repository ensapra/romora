package dev.romora.app

import android.app.Activity
import android.app.ActivityOptions
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.hardware.display.DisplayManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.util.TypedValue
import android.view.Display
import android.view.Gravity
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.webkit.WebView
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.util.concurrent.Executors

/**
 * Handhelds with two screens, such as the AYN Thor (see src/second_screen.rs): Romora itself
 * (MainActivity) sits on one screen and [GameArtActivity] fills the other with the picture of the
 * game picked in Romora. Games open over the art, so Romora stays at hand below them.
 *
 * "main" is Android's default display, the top screen of the Thor. The player says in Settings
 * which screen has the art; unset, it is the main one on a device whose second screen is built in,
 * and nothing changes for a phone with a TV or monitor connected.
 */
object SecondScreen {
  private const val TAG = "RomoraSecondScreen"
  private const val PREFS = "second_screen"
  private const val ART_ON = "art_on"
  const val MAIN = "main"
  const val SECOND = "second"
  const val OFF = "off"

  // Display.TYPE_INTERNAL, and TYPE_OVERLAY: Android's "Simulate secondary displays".
  private const val TYPE_INTERNAL = 1
  private const val TYPE_OVERLAY = 4

  /** Romora's own activity, while it lives. */
  @Volatile
  var ui: Activity? = null

  /** The art's activity, while it lives. */
  @Volatile
  var art: GameArtActivity? = null

  /** The last game shown, for an art screen that opens (again) later. */
  @Volatile
  var picture = GamePicture()
    private set

  private var lastPlaced = 0L

  /** Romora was put on the second screen here; a desktop mode may have opened it there itself. */
  private var moved = false

  /** The second screen, or null: one Android lets apps open on, a built-in one first. */
  fun second(context: Context): Display? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return null
    val manager = context.getSystemService(Context.DISPLAY_SERVICE) as DisplayManager
    val others = manager.displays.filter { it.displayId != Display.DEFAULT_DISPLAY && it.flags and Display.FLAG_PRIVATE == 0 }
    return others.firstOrNull { builtIn(it) } ?: others.firstOrNull()
  }

  /** Android has no public way to ask; where it doesn't say, the player switches this on. */
  private fun builtIn(display: Display): Boolean =
    try {
      val type = Display::class.java.getMethod("getType").invoke(display) as Int
      type == TYPE_INTERNAL || type == TYPE_OVERLAY
    } catch (e: Exception) {
      false
    }

  /** Which screen has the art: [MAIN], [SECOND] or [OFF]. */
  fun artOn(context: Context): String {
    val second = second(context) ?: return OFF
    val saved = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getString(ART_ON, null)
    return saved ?: if (builtIn(second)) MAIN else OFF
  }

  fun setArtOn(context: Context, value: String) {
    context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit().putString(ART_ON, value).apply()
  }

  /** The screens for the art and for Romora, or null when both screens aren't in use. */
  private fun places(context: Context): Pair<Int, Int>? {
    val second = second(context)?.displayId ?: return null
    return when (artOn(context)) {
      MAIN -> Display.DEFAULT_DISPLAY to second
      SECOND -> second to Display.DEFAULT_DISPLAY
      else -> null
    }
  }

  private fun on(display: Int): Bundle = ActivityOptions.makeBasic().setLaunchDisplayId(display).toBundle()

  @Suppress("DEPRECATION")
  private fun displayOf(activity: Activity): Int = activity.windowManager.defaultDisplay.displayId

  /**
   * Puts the art and Romora on their screens, Romora last so it keeps the controller. `raiseArt`
   * also brings art that something else covers to the front. Call it on the main thread.
   */
  fun place(raiseArt: Boolean = false) {
    val activity = ui ?: return
    if (activity.isFinishing || activity.isDestroyed) return
    val places = places(activity)
    try {
      if (places == null) {
        art?.finish()
        if (moved && displayOf(activity) != Display.DEFAULT_DISPLAY) bringUi(activity, Display.DEFAULT_DISPLAY)
        moved = false
        return
      }
      val (artDisplay, uiDisplay) = places
      val shown = art
      val artInPlace = shown != null && !shown.isFinishing && displayOf(shown) == artDisplay
      if (artInPlace && displayOf(activity) == uiDisplay && !raiseArt) return
      lastPlaced = SystemClock.elapsedRealtime()
      val intent = Intent(activity, GameArtActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_ANIMATION)
      activity.startActivity(intent, on(artDisplay))
      bringUi(activity, uiDisplay)
      moved = uiDisplay != Display.DEFAULT_DISPLAY
    } catch (e: Exception) {
      // A screen Android won't let apps open on: Romora stays as on any other device.
      Log.w(TAG, "Could not use the second screen: ${e.message}")
      art?.finish()
    }
  }

  private fun bringUi(activity: Activity, display: Int) {
    val intent = Intent(activity, activity.javaClass).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_NO_ANIMATION)
    activity.startActivity(intent, on(display))
  }

  /** Romora came to the front, perhaps opened again from the other screen's home. */
  fun uiResumed() {
    // Moving a task resumes it too: one placing at a time.
    if (SystemClock.elapsedRealtime() - lastPlaced > 1_500) place()
  }

  /** Told when nothing covers the art any more: the game over it closed, or left the screen. */
  var onArtBack: (() -> Unit)? = null

  /** The art got the controller (a touch on it, or the game over it closed): back to Romora. */
  fun giveFocusBack() {
    val activity = ui ?: return
    val display = places(activity)?.second ?: return
    if (displayOf(activity) != display) return
    try {
      bringUi(activity, display)
    } catch (e: Exception) {
      Log.w(TAG, "Could not return to Romora: ${e.message}")
    }
  }

  fun show(next: GamePicture) {
    picture = next
    art?.show(next)
  }

  /**
   * Opens a game, over the art when both screens are in use. Called by HandoffPlugin and, through
   * JNI, by src/launcher/android.rs.
   */
  @JvmStatic
  fun startGame(context: Context, intent: Intent) {
    val display = places(context)?.takeIf { art != null }?.first
    if (display == null) {
      context.startActivity(intent)
      return
    }
    try {
      context.startActivity(intent, on(display))
    } catch (e: SecurityException) {
      Log.w(TAG, "The game can't open on screen $display: ${e.message}")
      context.startActivity(intent)
    }
  }

  /**
   * "true" while something (the game) covers the art. Romora, on its own screen, then gets the
   * focus from a touch without the game having closed (launcher/mod.rs, on_focus_changed).
   */
  @JvmStatic
  fun gameInFront(@Suppress("UNUSED_PARAMETER") context: Context): String = (art?.inFront == false).toString()
}

/** What the art screen shows: files Romora keeps, and two lines of text. */
class GamePicture(val title: String = "", val line: String = "", val wallpaper: String? = null, val cover: String? = null)

/** The art: a wallpaper across the screen, or the cover over a blur of itself, with the game's name. */
class GameArtActivity : Activity() {
  /** Resumed: nothing covers it. Romora on the other screen doesn't pause it. */
  @Volatile
  var inFront = true
    private set

  private val main = Handler(Looper.getMainLooper())
  private val loader = Executors.newSingleThreadExecutor()
  private lateinit var backdrop: ImageView
  private lateinit var cover: ImageView
  private lateinit var title: TextView
  private lateinit var line: TextView

  @Volatile
  private var asked = 0

  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    // Android brought back only this screen, without Romora.
    if (SecondScreen.ui == null) {
      finish()
      return
    }
    SecondScreen.art = this
    window.addFlags(WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS)
    build()
    show(SecondScreen.picture)
  }

  private fun build() {
    val match = FrameLayout.LayoutParams.MATCH_PARENT
    val wrap = FrameLayout.LayoutParams.WRAP_CONTENT
    val root = FrameLayout(this).apply { setBackgroundColor(BACKGROUND) }
    backdrop = ImageView(this).apply { scaleType = ImageView.ScaleType.CENTER_CROP }
    root.addView(backdrop, FrameLayout.LayoutParams(match, match))
    cover = ImageView(this).apply {
      scaleType = ImageView.ScaleType.FIT_CENTER
      setPadding(dp(24), dp(24), dp(24), dp(96))
    }
    root.addView(cover, FrameLayout.LayoutParams(match, match))
    val shade = View(this).apply {
      background = GradientDrawable(GradientDrawable.Orientation.BOTTOM_TOP, intArrayOf(0xE6101014.toInt(), Color.TRANSPARENT))
    }
    root.addView(shade, FrameLayout.LayoutParams(match, dp(180), Gravity.BOTTOM))
    title = TextView(this).apply {
      setTextColor(Color.WHITE)
      setTextSize(TypedValue.COMPLEX_UNIT_SP, 28f)
      maxLines = 2
    }
    line = TextView(this).apply {
      setTextColor(0xCCFFFFFF.toInt())
      setTextSize(TypedValue.COMPLEX_UNIT_SP, 14f)
      maxLines = 1
    }
    val text = LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      setPadding(dp(28), 0, dp(28), dp(22))
      addView(title)
      addView(line)
    }
    root.addView(text, FrameLayout.LayoutParams(match, wrap, Gravity.BOTTOM))
    setContentView(root)
  }

  private fun dp(n: Int): Int = (n * resources.displayMetrics.density).toInt()

  /** Shows a game; pictures are read off the main thread, and only the newest one asked for shows. */
  fun show(picture: GamePicture) {
    val request = ++asked
    loader.execute {
      if (request != asked) return@execute
      val wallpaper = picture.wallpaper?.let { decode(it, 1920) }
      val front = if (wallpaper == null) picture.cover?.let { decode(it, 1080) } else null
      // Tiny, then stretched: a blur that works on every Android version.
      val behind = wallpaper ?: front?.let { Bitmap.createScaledBitmap(it, 12, 12, true) }
      main.post {
        if (request != asked || isDestroyed) return@post
        backdrop.setImageBitmap(behind)
        backdrop.alpha = if (wallpaper == null) 0.45f else 1f
        cover.setImageBitmap(front)
        title.text = picture.title
        line.text = picture.line
        if (behind != null) {
          val to = backdrop.alpha
          backdrop.alpha = 0f
          backdrop.animate().alpha(to).setDuration(280).start()
        }
      }
    }
  }

  /** The picture in `path`, no more than about twice `edge` pixels on its longer side. */
  private fun decode(path: String, edge: Int): Bitmap? =
    try {
      val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
      BitmapFactory.decodeFile(path, size)
      var sample = 1
      while (maxOf(size.outWidth, size.outHeight) / (sample * 2) >= edge) sample *= 2
      BitmapFactory.decodeFile(path, BitmapFactory.Options().apply { inSampleSize = sample })
    } catch (e: Throwable) {
      null
    }

  // An app can show the art for a moment while it swaps its own screens, so both wait a little.
  private val back = Runnable { if (inFront) SecondScreen.onArtBack?.invoke() }
  private val focusBack = Runnable { if (inFront && hasWindowFocus()) SecondScreen.giveFocusBack() }

  override fun onResume() {
    super.onResume()
    inFront = true
    main.removeCallbacks(back)
    main.postDelayed(back, SETTLE_MS)
  }

  override fun onPause() {
    super.onPause()
    inFront = false
  }

  override fun onWindowFocusChanged(hasFocus: Boolean) {
    super.onWindowFocusChanged(hasFocus)
    if (!hasFocus) return
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      window.insetsController?.let {
        it.systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        it.hide(WindowInsets.Type.systemBars())
      }
    }
    main.removeCallbacks(focusBack)
    main.postDelayed(focusBack, SETTLE_MS)
  }

  /** Back here must not show whatever is under the art. */
  @Deprecated("Deprecated in Java")
  override fun onBackPressed() = SecondScreen.giveFocusBack()

  override fun onDestroy() {
    if (SecondScreen.art === this) SecondScreen.art = null
    asked++
    main.removeCallbacksAndMessages(null)
    loader.shutdown()
    super.onDestroy()
  }

  private companion object {
    const val BACKGROUND = 0xFF101014.toInt()
    const val SETTLE_MS = 500L
  }
}

@InvokeArg
class ArtOnArgs {
  lateinit var artOn: String
}

@InvokeArg
class GamePictureArgs {
  var title: String = ""
  var line: String = ""
  var wallpaper: String? = null
  var cover: String? = null
}

@TauriPlugin
class SecondScreenPlugin(private val activity: Activity) : Plugin(activity) {
  private var webView: WebView? = null

  private val screens = object : DisplayManager.DisplayListener {
    override fun onDisplayAdded(displayId: Int) = changed()
    override fun onDisplayRemoved(displayId: Int) = changed()
    override fun onDisplayChanged(displayId: Int) {}
  }

  override fun load(webView: WebView) {
    super.load(webView)
    this.webView = webView
    SecondScreen.ui = activity
    SecondScreen.onArtBack = { tell("romora-art-back") }
    val startedAt = density()
    webView.addOnLayoutChangeListener { view, left, _, right, _, oldLeft, _, oldRight, _ ->
      if (right - left == oldRight - oldLeft && density() == startedAt) return@addOnLayoutChangeListener
      // The page may only set its own scale (src/lib/utils/screenFit.ts) with this on.
      if (density() != startedAt) (view as WebView).settings.useWideViewPort = true
      view.post { tell("romora-screen-fit", fit()) }
    }
    displays().registerDisplayListener(screens, Handler(Looper.getMainLooper()))
    webView.post { SecondScreen.place() }
  }

  private fun displays() = activity.getSystemService(Context.DISPLAY_SERVICE) as DisplayManager

  /** A screen came or went (a monitor, a handheld that turns one off). */
  private fun changed() {
    SecondScreen.place()
    tell("romora-screens")
  }

  private fun tell(event: String, detail: JSObject = JSObject()) {
    webView?.evaluateJavascript("window.dispatchEvent(new CustomEvent('$event', { detail: $detail }))", null)
  }

  private fun density(): Float = activity.resources.displayMetrics.density

  /**
   * The page's width in pixels and the density of the screen it is on now. Android's WebView
   * keeps drawing at the density of the screen it started on.
   */
  private fun fit() = JSObject().apply {
    put("width", webView?.width ?: 0)
    put("density", density().toDouble())
  }

  override fun onResume(activity: AppCompatActivity) {
    super.onResume(activity)
    SecondScreen.uiResumed()
  }

  override fun onDestroy(activity: AppCompatActivity) {
    super.onDestroy(activity)
    if (activity !== this.activity) return
    displays().unregisterDisplayListener(screens)
    if (SecondScreen.ui === activity) SecondScreen.ui = null
    SecondScreen.art?.finish()
  }

  /** `available`: there is a second screen; `art_on`: which one has the art (main, second or off). */
  @Command
  fun state(invoke: Invoke) {
    invoke.resolve(JSObject().apply {
      put("available", SecondScreen.second(activity) != null)
      put("art_on", SecondScreen.artOn(activity))
    })
  }

  @Command
  fun screenFit(invoke: Invoke) {
    activity.runOnUiThread { invoke.resolve(fit()) }
  }

  @Command
  fun setArtOn(invoke: Invoke) {
    SecondScreen.setArtOn(activity, invoke.parseArgs(ArtOnArgs::class.java).artOn)
    activity.runOnUiThread {
      SecondScreen.place()
      invoke.resolve()
    }
  }

  @Command
  fun show(invoke: Invoke) {
    val a = invoke.parseArgs(GamePictureArgs::class.java)
    SecondScreen.show(GamePicture(a.title, a.line, a.wallpaper, a.cover))
    invoke.resolve()
  }

  /** Brings the art back over a game the player left open. */
  @Command
  fun raise(invoke: Invoke) {
    activity.runOnUiThread {
      SecondScreen.place(raiseArt = true)
      invoke.resolve()
    }
  }
}
