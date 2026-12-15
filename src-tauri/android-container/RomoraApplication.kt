package dev.romora.app

import android.app.Application
import android.content.Context
import android.content.pm.PackageManager
import android.util.Log
import java.io.File
import com.ensapra.whitebox.WhiteBoxCore
import com.ensapra.whitebox.app.configuration.ClientConfiguration

/**
 * Romora's Application (scripts/android-container.mjs sets it). When the player has switched on
 * the app container (Settings > Store > Experimental), it starts the WhiteBox engine in every
 * Romora process, so Android apps can run inside Romora: their private folders then live in
 * Romora's own storage, where save sync reaches them. The engine's processes (`:black`, `:p0`…)
 * start this class too; Tauri itself only starts in MainActivity, so they never load Romora's
 * Rust side. With the switch off, nothing of the engine runs.
 */
class RomoraApplication : Application() {
  override fun attachBaseContext(base: Context) {
    super.attachBaseContext(base)
    if (!ContainerSwitch.wanted(base)) return
    try {
      WhiteBoxCore.get().doAttachBaseContext(base, RomoraContainerConfig(base.packageName))
      ContainerSwitch.running = true
    } catch (e: Throwable) {
      Log.e(TAG, "Could not start the app container", e)
    }
  }

  override fun onCreate() {
    super.onCreate()
    if (!ContainerSwitch.running) return
    try {
      WhiteBoxCore.get().doCreate()
    } catch (e: Throwable) {
      Log.e(TAG, "Could not create the app container", e)
    }
  }

  private companion object {
    const val TAG = "RomoraContainer"
  }
}

/**
 * Whether the engine runs. The switch is a file in Romora's own folder, because the engine has to
 * start before anything else in the process (before Tauri and Romora's settings), so a change
 * applies when Romora next starts. Test builds force it on with manifest meta-data.
 */
object ContainerSwitch {
  private const val FILE = "app-container-on"
  private const val FORCE = "dev.romora.container.force_on"

  /** True once the engine started in this process. */
  @Volatile
  var running = false

  fun wanted(context: Context): Boolean = File(context.noBackupFilesDir, FILE).exists() || forced(context)

  /** Sets the switch; returns whether it changed. */
  fun set(context: Context, on: Boolean): Boolean {
    val file = File(context.noBackupFilesDir, FILE)
    if (file.exists() == on) return false
    if (on) file.createNewFile() else file.delete()
    return true
  }

  private fun forced(context: Context): Boolean = try {
    @Suppress("DEPRECATION")
    context.packageManager.getApplicationInfo(context.packageName, PackageManager.GET_META_DATA)
      .metaData?.getBoolean(FORCE, false) == true
  } catch (_: Throwable) {
    false
  }
}

/** Romora's choices for the engine. Every default that reaches outside the device is off. */
private class RomoraContainerConfig(private val host: String) : ClientConfiguration() {
  override fun getHostPackageName(): String = host
  // No always-on foreground service and notification; the engine starts its server on demand.
  override fun isEnableDaemonService(): Boolean = false
  override fun isHideRoot(): Boolean = false
  // Apps inside the container may not install other apps through it.
  override fun requestInstallPackage(file: java.io.File?, userId: Int): Boolean = false
}
