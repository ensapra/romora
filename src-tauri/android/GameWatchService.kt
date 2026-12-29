package dev.romora.app

import android.app.AppOpsManager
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
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.Process
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.content.ContextCompat

/**
 * The game watch, for src/launcher/game_watch.rs (Rust calls these through JNI). While a game
 * Romora started is open, GameWatchService keeps Romora running so its saves sync with RomM as
 * soon as the game closes. With "Usage access" allowed, [state] tells Rust when another app
 * (the home screen, recent apps) took the screen from the game: Android shows nothing else of
 * another app closing. Only the game's own events are read, and nothing leaves the device.
 */
object GameWatch {
  private const val TAG = "RomoraGameWatch"
  /** The game must stay off the screen this long before it counts as closed. */
  private const val LEFT_AFTER_MS = 8_000L
  /** Each look reads this far back again, for events Android records late. */
  private const val OVERLAP_MS = 30_000L

  /** Rust started the watch in this process; false in a service Android restarted on its own. */
  @Volatile
  var attached = false

  private var gameId: String? = null
  private var pkg = ""
  private var since = 0L
  private var firstLook = true
  private var gameSeen = false
  private var gameResumed = 0L
  private var gamePaused = 0L
  private var otherResumed = 0L
  private var ownResumed = 0L

  /** Starts watching a game Android just opened. `pkg`: its app, or empty when Usage access can't see it. */
  @JvmStatic
  fun start(context: Context, id: String, title: String, pkg: String) {
    attached = true
    val app = context.applicationContext
    val now = System.currentTimeMillis()
    reset(id, pkg, now)
    val intent = Intent(app, GameWatchService::class.java)
      .putExtra(GameWatchService.GAME, id).putExtra(GameWatchService.TITLE, title)
      .putExtra(GameWatchService.PACKAGE, pkg).putExtra(GameWatchService.SINCE, now)
    // Romora is in front here (the player just pressed Play), so Android allows the start.
    ContextCompat.startForegroundService(app, intent)
  }

  /** Stops the service if it still watches this game. */
  @JvmStatic
  fun stop(context: Context, id: String) {
    synchronized(this) {
      if (gameId != id) return
      gameId = null
    }
    val app = context.applicationContext
    app.stopService(Intent(app, GameWatchService::class.java))
  }

  @Synchronized
  fun reset(id: String, pkg: String, since: Long) {
    gameId = id
    this.pkg = pkg
    this.since = since - 2_000
    firstLook = true
    gameSeen = false
    gameResumed = 0
    gamePaused = 0
    otherResumed = 0
    ownResumed = 0
  }

  /** "true" when Romora may read which app is on screen (Usage access). */
  @JvmStatic
  fun usageAccess(context: Context): String = hasUsageAccess(context).toString()

  fun hasUsageAccess(context: Context): Boolean {
    val ops = context.getSystemService(Context.APP_OPS_SERVICE) as AppOpsManager
    val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      ops.unsafeCheckOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS, Process.myUid(), context.packageName)
    } else {
      @Suppress("DEPRECATION")
      ops.checkOpNoThrow(AppOpsManager.OPSTR_GET_USAGE_STATS, Process.myUid(), context.packageName)
    }
    return if (mode == AppOpsManager.MODE_DEFAULT) {
      context.checkCallingOrSelfPermission(android.Manifest.permission.PACKAGE_USAGE_STATS) == PackageManager.PERMISSION_GRANTED
    } else {
      mode == AppOpsManager.MODE_ALLOWED
    }
  }

  /**
   * What Usage access shows of the game: "open"; "left" (another app has had the screen for a
   * while, the screen being on: a locked screen is not a closed game); "back" (Romora took the
   * screen: its own return handles that); "waiting" (the game hasn't shown yet); or "unknown"
   * (no Usage access, or nothing to watch).
   */
  @JvmStatic
  @Synchronized
  fun state(context: Context, id: String): String {
    if (id != gameId || pkg.isEmpty() || !hasUsageAccess(context)) return "unknown"
    val now = System.currentTimeMillis()
    try {
      val usage = context.getSystemService(Context.USAGE_STATS_SERVICE) as UsageStatsManager
      // The first look reads everything since the launch (also after a restart of the service).
      val events = usage.queryEvents(if (firstLook) since else maxOf(since, now - OVERLAP_MS), now)
      firstLook = false
      val e = UsageEvents.Event()
      // Latest times only, so reading an event twice changes nothing.
      while (events.hasNextEvent()) {
        events.getNextEvent(e)
        if (e.timeStamp < since) continue
        @Suppress("DEPRECATION")
        val resumed = e.eventType == UsageEvents.Event.MOVE_TO_FOREGROUND
        @Suppress("DEPRECATION")
        val paused = e.eventType == UsageEvents.Event.MOVE_TO_BACKGROUND
        when {
          e.packageName == pkg && resumed -> { gameSeen = true; gameResumed = maxOf(gameResumed, e.timeStamp) }
          e.packageName == pkg && paused -> gamePaused = maxOf(gamePaused, e.timeStamp)
          resumed && e.packageName == context.packageName -> ownResumed = maxOf(ownResumed, e.timeStamp)
          resumed -> otherResumed = maxOf(otherResumed, e.timeStamp)
        }
      }
    } catch (e: Exception) {
      Log.w(TAG, "Could not read app usage: ${e.message}")
      return "unknown"
    }
    if (!gameSeen) return "waiting"
    if (gameResumed >= gamePaused) return "open"
    if (ownResumed >= gamePaused) return "back"
    val screenOn = (context.getSystemService(Context.POWER_SERVICE) as PowerManager).isInteractive
    return if (otherResumed >= gamePaused && screenOn && now - gamePaused >= LEFT_AFTER_MS) "left" else "open"
  }
}

/**
 * Keeps Romora running, with a notification, while a game it started is open (see [GameWatch]).
 * Rust stops it once the game's saves synced. If Android ends Romora anyway, it restarts this
 * service on its own, without Romora's Rust side: the service then waits for the game to go,
 * posts a notification that opens Romora (whose start syncs the waiting saves) and stops.
 */
class GameWatchService : Service() {
  private val handler = Handler(Looper.getMainLooper())
  /** Locking the device with the game open: what it saved so far syncs then. */
  private val locked = object : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
      if (GameWatch.attached) SaveCheck.now(context)
    }
  }

  override fun onCreate() {
    super.onCreate()
    ContextCompat.registerReceiver(this, locked, IntentFilter(Intent.ACTION_SCREEN_OFF), ContextCompat.RECEIVER_NOT_EXPORTED)
  }

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val id = intent?.getStringExtra(GAME)
    val title = intent?.getStringExtra(TITLE) ?: "your game"
    if (intent == null || id == null) {
      stopSelf()
      return START_NOT_STICKY
    }
    channel()
    val shown = notification(title, "Romora syncs its saves with RomM when you close it.")
    try {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
        startForeground(ONGOING, shown, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
      } else {
        startForeground(ONGOING, shown)
      }
    } catch (e: Exception) {
      Log.w(TAG, "Could not keep Romora running during the game: ${e.message}")
      stopSelf()
      return START_NOT_STICKY
    }
    // A new game replaces whatever this service waited for.
    handler.removeCallbacksAndMessages(null)
    if (!GameWatch.attached) recover(id, title, intent.getStringExtra(PACKAGE).orEmpty(), intent.getLongExtra(SINCE, System.currentTimeMillis()))
    // Ends on its own after a very long time, in case nothing stops it.
    handler.postDelayed({ stopSelf() }, MAX_MS)
    return START_REDELIVER_INTENT
  }

  /** Android restarted the service after ending Romora: waits for the game to go, then asks to open Romora. */
  private fun recover(id: String, title: String, pkg: String, since: Long) {
    GameWatch.reset(id, pkg, since)
    val look = object : Runnable {
      override fun run() {
        when (GameWatch.state(this@GameWatchService, id)) {
          // Romora is open again: its start syncs the saves.
          "back" -> stopSelf()
          "open", "waiting" -> handler.postDelayed(this, RECOVERY_TICK_MS)
          else -> {
            val text = "Open Romora to sync $title's saves with RomM."
            getSystemService(NotificationManager::class.java)?.notify(REMINDER, notification(title, text, ongoing = false))
            stopSelf()
          }
        }
      }
    }
    handler.postDelayed(look, RECOVERY_TICK_MS)
  }

  override fun onDestroy() {
    handler.removeCallbacksAndMessages(null)
    unregisterReceiver(locked)
    super.onDestroy()
  }

  private fun channel() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
    val manager = getSystemService(NotificationManager::class.java) ?: return
    if (manager.getNotificationChannel(CHANNEL) != null) return
    manager.createNotificationChannel(
      NotificationChannel(CHANNEL, "Save sync while playing", NotificationManager.IMPORTANCE_LOW).apply {
        description = "Shown while a game is open, so its saves sync with RomM when it closes."
        setShowBadge(false)
      },
    )
  }

  private fun notification(title: String, text: String, ongoing: Boolean = true): Notification {
    val open = packageManager.getLaunchIntentForPackage(packageName)?.let {
      PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
    return NotificationCompat.Builder(this, CHANNEL)
      .setSmallIcon(android.R.drawable.stat_notify_sync)
      .setContentTitle(if (ongoing) "Playing $title" else "$title's saves are waiting")
      .setContentText(text)
      .setContentIntent(open)
      .setOngoing(ongoing)
      .setAutoCancel(!ongoing)
      .setOnlyAlertOnce(true)
      .setPriority(NotificationCompat.PRIORITY_LOW)
      .setCategory(if (ongoing) NotificationCompat.CATEGORY_SERVICE else NotificationCompat.CATEGORY_REMINDER)
      .build()
  }

  companion object {
    private const val TAG = "RomoraGameWatch"
    private const val CHANNEL = "game_watch"
    private const val ONGOING = 4101
    private const val REMINDER = 4102
    private const val RECOVERY_TICK_MS = 5_000L
    private const val MAX_MS = 12 * 60 * 60 * 1000L
    const val GAME = "game"
    const val TITLE = "title"
    const val PACKAGE = "package"
    const val SINCE = "since"
  }
}
