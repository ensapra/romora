package dev.romora.app

import android.Manifest
import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.app.usage.UsageEvents
import android.app.usage.UsageStatsManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.PowerManager
import android.provider.Settings
import android.util.Log
import androidx.core.app.ActivityCompat
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat
import java.lang.ref.WeakReference

/** Turns [SaveWatchService] on and off: on while saves sync with RomM (src/background.rs). */
object SaveWatch {
  private const val TAG = "RomoraSaveWatch"
  private const val ON = "instant"
  private const val ASKED = "asked_to_notify"
  /** Romora's window, to ask for notifications in. */
  @Volatile
  private var window = WeakReference<Activity>(null)

  fun openedIn(activity: Activity) {
    window = WeakReference(activity)
  }

  /** Called whenever Romora opens or comes back to the front. */
  @JvmStatic
  fun set(context: Context, on: String) {
    val app = context.applicationContext
    prefs(app).edit().putBoolean(ON, on == "true").apply()
    if (on != "true") app.stopService(Intent(app, SaveWatchService::class.java))
    else {
      askToNotify()
      // Also when it runs: Android only shows the notification once it is posted again after the
      // player allowed it.
      start(app)
    }
  }

  /** Android 13+ hides every notification until the player allows them. Asked once. */
  private fun askToNotify() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
    val activity = window.get() ?: return
    val name = Manifest.permission.POST_NOTIFICATIONS
    if (ContextCompat.checkSelfPermission(activity, name) == PackageManager.PERMISSION_GRANTED) return
    activity.runOnUiThread {
      if (activity.isFinishing || prefs(activity).getBoolean(ASKED, false)) return@runOnUiThread
      prefs(activity).edit().putBoolean(ASKED, true).apply()
      ActivityCompat.requestPermissions(activity, arrayOf(name), 4205)
    }
  }

  fun isOn(context: Context) = prefs(context).getBoolean(ON, false)

  fun start(context: Context) {
    try {
      ContextCompat.startForegroundService(context, Intent(context, SaveWatchService::class.java))
    } catch (e: Exception) {
      // Android only allows it from the window, a restart or an update; the check now and then goes on.
      Log.w(TAG, "Could not start: ${e.message}")
    }
  }

  private fun prefs(context: Context) = context.getSharedPreferences("save_check", Context.MODE_PRIVATE)
}

/** The device restarted, or Romora was updated. */
class SaveWatchStart : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    if (SaveWatch.isOn(context)) SaveWatch.start(context)
  }
}

/**
 * Keeps Romora running, with a notification, and has the saves checked ([SaveCheck.now]) when an
 * app games are played in leaves the screen or the device is locked in it. It sees that through
 * "Usage access", which its notification asks for; without it, every lock checks. Looks only while the screen is on. Android
 * starts it again if it ended Romora.
 */
class SaveWatchService : Service() {
  private val thread = HandlerThread("romora-save-watch")
  private lateinit var handler: Handler
  /** The app on screen, and since when. */
  private var front: String? = null
  private var frontSince = 0L
  private var lookedAt = 0L
  /** Whether the notification last said that Usage access is missing. */
  private var asks: Boolean? = null

  private val tick = object : Runnable {
    override fun run() {
      look()
      handler.postDelayed(this, TICK_MS)
    }
  }

  private val screen = object : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
      handler.removeCallbacks(tick)
      if (intent.action == Intent.ACTION_SCREEN_ON) {
        handler.post(tick)
        return
      }
      look()
      val app = front
      if (app == null || played(app)) SaveCheck.now(context)
    }
  }

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onCreate() {
    super.onCreate()
    thread.start()
    handler = Handler(thread.looper)
    val changes = IntentFilter(Intent.ACTION_SCREEN_ON).apply { addAction(Intent.ACTION_SCREEN_OFF) }
    ContextCompat.registerReceiver(this, screen, changes, null, handler, ContextCompat.RECEIVER_NOT_EXPORTED)
    if ((getSystemService(Context.POWER_SERVICE) as PowerManager).isInteractive) handler.post(tick)
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    try {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
        startForeground(NOTICE, notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
      } else {
        startForeground(NOTICE, notification())
      }
    } catch (e: Exception) {
      Log.w(TAG, "Could not keep Romora running: ${e.message}")
      stopSelf()
      return START_NOT_STICKY
    }
    if (!SaveWatch.isOn(this)) {
      stopSelf()
      return START_NOT_STICKY
    }
    running = true
    return START_STICKY
  }

  override fun onDestroy() {
    running = false
    unregisterReceiver(screen)
    thread.quitSafely()
    super.onDestroy()
  }

  /** Follows which app is on screen since the last look, and checks the saves when a game's left it. */
  private fun look() {
    val access = GameWatch.hasUsageAccess(this)
    if (asks != !access) getSystemService(NotificationManager::class.java)?.notify(NOTICE, notification())
    if (!access) {
      front = null
      return
    }
    try {
      val now = System.currentTimeMillis()
      // The first look goes back to before Android restarted this; later ones a little, for
      // events Android notes late.
      val from = if (lookedAt == 0L) now - FIRST_LOOK_MS else lookedAt - OVERLAP_MS
      val events = (getSystemService(Context.USAGE_STATS_SERVICE) as UsageStatsManager).queryEvents(from, now) ?: return
      lookedAt = now
      val left = mutableSetOf<String>()
      val e = UsageEvents.Event()
      while (events.hasNextEvent()) {
        events.getNextEvent(e)
        @Suppress("DEPRECATION")
        val shown = e.eventType == UsageEvents.Event.MOVE_TO_FOREGROUND
        if (!shown || e.timeStamp <= frontSince) continue
        front?.let { if (it != e.packageName) left += it }
        front = e.packageName
        frontSince = e.timeStamp
      }
      if (left.any { played(it) }) SaveCheck.now(this)
    } catch (e: Exception) {
      Log.w(TAG, "Could not look at the app on screen: ${e.message}")
    }
  }

  /** Whether games are played in the app `name`. Asked anew each time: it is rare, and it changes. */
  private fun played(name: String): Boolean = name != packageName && name in SaveCheck.playedIn(this)

  private fun notification(): Notification {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      val manager = getSystemService(NotificationManager::class.java)
      // Up to 0.1.4-beta.4, without an icon in the status bar. Android keeps a channel's importance.
      manager?.deleteNotificationChannel("save_watch")
      manager?.createNotificationChannel(
        NotificationChannel(CHANNEL, "Save sync when a game closes", NotificationManager.IMPORTANCE_LOW).apply {
          description = "Shown while Romora waits for a game to close, so its saves sync with RomM right away."
          setShowBadge(false)
        },
      )
    }
    val ask = !GameWatch.hasUsageAccess(this)
    asks = ask
    val screen = if (ask) Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS) else packageManager.getLaunchIntentForPackage(packageName)
    val open = screen?.let {
      PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
    return NotificationCompat.Builder(this, CHANNEL)
      .setSmallIcon(android.R.drawable.stat_notify_sync)
      .setContentTitle(if (ask) "Saves sync when you lock the device" else "Saves sync when you close a game")
      .setContentText(if (ask) "Tap to allow Usage access for Romora, so they also sync when you close a game." else null)
      .setContentIntent(open)
      .setOngoing(true)
      .setPriority(NotificationCompat.PRIORITY_LOW)
      .setCategory(NotificationCompat.CATEGORY_SERVICE)
      .build()
  }

  companion object {
    @Volatile
    var running = false
    private const val TAG = "RomoraSaveWatch"
    private const val CHANNEL = "save_sync"
    private const val NOTICE = 4204
    private const val TICK_MS = 5_000L
    private const val OVERLAP_MS = 30_000L
    private const val FIRST_LOOK_MS = 12 * 60 * 60 * 1000L
  }
}
