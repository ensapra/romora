package dev.romora.app

import android.content.Context
import androidx.core.content.FileProvider
import java.io.File

/**
 * Shares one ROM with an emulator app as a content:// link through Romora's FileProvider
 * (scripts/android-setup.mjs lists the folders it may share). Rust calls this by name
 * (src/launcher/android.rs): going through Kotlin compiles the FileProvider call against the
 * androidx version the APK ships, instead of guessing its signature over JNI.
 */
object RomShare {
  @JvmStatic
  fun contentUri(context: Context, path: String): String =
    FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", File(path)).toString()
}
