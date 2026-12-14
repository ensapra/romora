package dev.romora.app

import android.app.ActivityManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.os.IBinder
import android.os.Process
import android.util.Log

/**
 * EXPERIMENTAL container build only. Swiping away Romora and its games in recent apps should end
 * everything, but the engine's server and the games' processes outlive their cards. This started
 * (never bound, no notification) service only listens for removed cards: once none of Romora's
 * cards is left, it ends every process of this app, itself last.
 */
class ContainerTaskService : Service() {
  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int = START_NOT_STICKY

  override fun onTaskRemoved(rootIntent: Intent?) {
    super.onTaskRemoved(rootIntent)
    val am = getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
    if (am.appTasks.isNotEmpty()) return
    Log.i(TAG, "Every card is gone: stopping the app container")
    val me = Process.myPid()
    for (p in am.runningAppProcesses.orEmpty()) {
      if (p.uid == Process.myUid() && p.pid != me) Process.killProcess(p.pid)
    }
    stopSelf()
    Process.killProcess(me)
  }

  companion object {
    private const val TAG = "RomoraContainer"

    /** Starts listening; only allowed while Romora is in front, so callers ignore a refusal. */
    fun start(context: Context) {
      try {
        context.startService(Intent(context, ContainerTaskService::class.java))
      } catch (e: Exception) {
        Log.w(TAG, "Could not watch recent apps: ${e.message}")
      }
    }
  }
}
