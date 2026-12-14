package dev.romora.app

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import java.io.File
import com.ensapra.whitebox.WhiteBoxCore

/**
 * EXPERIMENTAL container build only: lets the CI emulator test (scripts/android-container-test.sh)
 * install and start apps in the container without driving Romora's screens. Only the shell and
 * system can send to it: the manifest guards it with android.permission.DUMP.
 *
 *   am broadcast -n <app>/dev.romora.app.ContainerTestReceiver -a dev.romora.container.INSTALL --es path <apk>
 *   am broadcast -n <app>/dev.romora.app.ContainerTestReceiver -a dev.romora.container.START --es package <pkg>
 *       [--es action <action>] [--es activity <activity>] [--es rom <path>] [--es data <uri>]
 *
 * With rom, the game goes as a content:// link from Romora's FileProvider, as Play sends it.
 *
 * Results go to logcat under the tag RomoraContainerTest.
 */
class ContainerTestReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val pending = goAsync()
    Thread {
      try {
        when (intent.action) {
          "dev.romora.container.INSTALL" -> {
            val path = intent.getStringExtra("path") ?: error("missing path")
            val result = WhiteBoxCore.get().installPackageAsUser(File(path), 0)
            Log.i(TAG, "INSTALL success=${result.success} package=${result.packageName} msg=${result.msg}")
          }
          "dev.romora.container.START" -> {
            val pkg = intent.getStringExtra("package") ?: error("missing package")
            val action = intent.getStringExtra("action") ?: Intent.ACTION_MAIN
            val data = intent.getStringExtra("rom")?.let { RomShare.contentUri(context, it) }
              ?: intent.getStringExtra("data")
            ContainerLaunch.start(pkg, action, intent.getStringExtra("activity"), data, emptyMap())
            Log.i(TAG, "START sent package=$pkg action=$action data=$data")
          }
          else -> Log.w(TAG, "unknown action ${intent.action}")
        }
      } catch (t: Throwable) {
        Log.e(TAG, "FAILED ${intent.action}", t)
      } finally {
        pending.finish()
      }
    }.start()
  }

  companion object {
    const val TAG = "RomoraContainerTest"
  }
}
