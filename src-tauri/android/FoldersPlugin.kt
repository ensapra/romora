package dev.romora.app

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.provider.DocumentsContract
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class FolderArgs {
  lateinit var path: String
}

/**
 * Shows a folder in Android's Files app (src/platform/mod.rs `open_folder`). Folders in Romora's
 * own storage go through [RomoraDocumentsProvider]; folders in shared storage through Android's
 * own storage provider. Files apps differ in what they open, so this tries the folder itself,
 * then its storage's top level, then the folder picker pointed at it.
 */
@TauriPlugin
class FoldersPlugin(private val activity: Activity) : Plugin(activity) {

  /** The folder as a document (provider authority, document id, root id), or null. */
  private fun documentOf(path: String): Triple<String, String, String>? {
    val file = File(path).canonicalFile
    val own = activity.dataDir.canonicalFile
    if (file.path.startsWith(own.path + File.separator)) {
      val id = file.relativeTo(own).path
      val top = id.substringBefore(File.separator)
      if (top !in RomoraDocumentsProvider.FOLDERS) return null
      return Triple(RomoraDocumentsProvider.authority(activity.packageName), id, RomoraDocumentsProvider.ROOT)
    }
    val shared = Environment.getExternalStorageDirectory().canonicalFile
    if (file == shared || file.path.startsWith(shared.path + File.separator)) {
      return Triple("com.android.externalstorage.documents", "primary:" + file.relativeTo(shared).path, "primary")
    }
    return null
  }

  private fun tryStart(intent: Intent): Boolean = try {
    activity.startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION))
    true
  } catch (e: ActivityNotFoundException) {
    false
  } catch (e: SecurityException) {
    false
  }

  @Command
  fun openFolder(invoke: Invoke) {
    val path = invoke.parseArgs(FolderArgs::class.java).path
    val doc = documentOf(path)
    if (doc == null) {
      invoke.reject("This folder can't be shown in the Files app.")
      return
    }
    val (authority, id, root) = doc
    val folder = DocumentsContract.buildDocumentUri(authority, id)
    val opened = activity.runCatching {
      tryStart(Intent(Intent.ACTION_VIEW).setDataAndType(folder, DocumentsContract.Document.MIME_TYPE_DIR)) ||
        tryStart(Intent(Intent.ACTION_VIEW).setDataAndType(DocumentsContract.buildRootUri(authority, root), DocumentsContract.Root.MIME_TYPE_ITEM)) ||
        tryStart(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).putExtra(DocumentsContract.EXTRA_INITIAL_URI, folder as Uri))
    }.getOrDefault(false)
    if (opened) invoke.resolve() else invoke.reject("No Files app could open this folder.")
  }
}
