package dev.romora.app

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import org.json.JSONArray
import kotlin.concurrent.thread

/**
 * The background save check (Settings › Saves): Android starts [SaveCheckJob] now and then, also
 * after a restart of the device, and Rust (src/background.rs) looks for new saves and syncs them.
 * Romora's window isn't opened. Android decides the exact moment: at most every 15 minutes, less
 * often while the device sleeps, and only with a connection.
 */
object SaveCheck {
  private const val TAG = "RomoraSaveCheck"
  private const val JOB = 4201
  private const val EVERY_MS = 15 * 60 * 1000L
  private const val CHANNEL = "save_check"
  private const val NOTICE = 4202

  /** Turns the check on ("true") or off. Called at each start of Romora too; keeps a job already there. */
  @JvmStatic
  fun schedule(context: Context, on: String) {
    val jobs = context.getSystemService(Context.JOB_SCHEDULER_SERVICE) as JobScheduler
    if (on != "true") {
      jobs.cancel(JOB)
      return
    }
    if (jobs.allPendingJobs.any { it.id == JOB }) return
    val job = JobInfo.Builder(JOB, ComponentName(context, SaveCheckJob::class.java))
      .setPeriodic(EVERY_MS)
      .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY)
      .setPersisted(true)
      .build()
    if (jobs.schedule(job) != JobScheduler.RESULT_SUCCESS) throw IllegalStateException("Android did not accept the background check")
  }

  /** Looks for new saves and syncs them; blocks until done. */
  fun run(context: Context) {
    System.loadLibrary("romora_lib")
    val app = context.applicationContext
    // Tauri's config and data folder on Android (its PathPlugin) is the app's data folder.
    val asks = JSONArray(check(app, app.applicationInfo.dataDir, app.cacheDir.absolutePath))
    notify(app, (0 until asks.length()).map { asks.getString(it) })
  }

  /** The names of the games whose saves need the player's decision, as a JSON list. */
  private external fun check(context: Context, dataDir: String, cacheDir: String): String

  /** Tells the player which games need a decision: once for the same games, not at every check. */
  private fun notify(context: Context, games: List<String>) {
    val manager = context.getSystemService(NotificationManager::class.java) ?: return
    val told = context.getSharedPreferences("save_check", Context.MODE_PRIVATE)
    val now = games.sorted().joinToString("\n")
    if (told.getString("told", "") == now) return
    told.edit().putString("told", now).apply()
    if (games.isEmpty()) {
      manager.cancel(NOTICE)
      return
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      manager.createNotificationChannel(NotificationChannel(CHANNEL, "Saves that need you", NotificationManager.IMPORTANCE_DEFAULT).apply {
        description = "Shown when a save changed both here and on RomM, so you choose which to keep."
      })
    }
    val open = context.packageManager.getLaunchIntentForPackage(context.packageName)?.let {
      PendingIntent.getActivity(context, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
    }
    manager.notify(NOTICE, NotificationCompat.Builder(context, CHANNEL)
      .setSmallIcon(android.R.drawable.stat_notify_sync)
      .setContentTitle("Choose which save to keep")
      .setContentText(games.joinToString(", "))
      .setContentIntent(open)
      .setAutoCancel(true)
      .build())
  }

  fun failed(e: Throwable) {
    Log.w(TAG, "The background save check failed", e)
  }
}

/** One background check, started by Android. */
class SaveCheckJob : JobService() {
  override fun onStartJob(params: JobParameters): Boolean {
    thread(name = "romora-save-check") {
      try {
        SaveCheck.run(this)
      } catch (e: Throwable) {
        SaveCheck.failed(e)
      }
      // Not tried again early: the next one comes by itself.
      jobFinished(params, false)
    }
    return true
  }

  /** Android wants it to end (no connection any more, or it took too long): the next one carries on. */
  override fun onStopJob(params: JobParameters): Boolean = false
}
