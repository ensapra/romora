package dev.romora.app

import android.app.Application
import android.content.Context
import android.util.Log
import com.ensapra.whitebox.WhiteBoxCore
import com.ensapra.whitebox.app.configuration.ClientConfiguration

/**
 * EXPERIMENTAL container build only (scripts/android-container.mjs sets it as the app's
 * Application). Starts the WhiteBox engine in every Romora process, so Android apps can run
 * inside Romora: their private folders then live in Romora's own storage, where save sync reaches
 * them. The engine's processes (`:black`, `:p0`…) start this class too; Tauri itself only starts
 * in MainActivity, so they never load Romora's Rust side.
 */
class RomoraApplication : Application() {
  override fun attachBaseContext(base: Context) {
    super.attachBaseContext(base)
    try {
      WhiteBoxCore.get().doAttachBaseContext(base, RomoraContainerConfig(base.packageName))
    } catch (e: Throwable) {
      Log.e(TAG, "Could not start the app container", e)
    }
  }

  override fun onCreate() {
    super.onCreate()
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

/** Romora's choices for the engine. Every default that reaches outside the device is off. */
private class RomoraContainerConfig(private val host: String) : ClientConfiguration() {
  override fun getHostPackageName(): String = host
  // No always-on foreground service and notification; the engine starts its server on demand.
  override fun isEnableDaemonService(): Boolean = false
  // Start the game straight away, without the engine's own splash screen in between.
  override fun isEnableLauncherActivity(): Boolean = false
  override fun isHideRoot(): Boolean = false
  // Apps inside the container may not install other apps through it.
  override fun requestInstallPackage(file: java.io.File?, userId: Int): Boolean = false
}
