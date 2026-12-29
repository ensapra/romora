package dev.romora.app

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors

@InvokeArg
class TreeArgs {
  lateinit var treeUri: String
}

@InvokeArg
class CopyDocumentArgs {
  lateinit var uri: String
  lateinit var destination: String
  var maxBytes: Long? = null
}

@InvokeArg
class CopyDirectoryArgs {
  lateinit var treeUri: String
  lateinit var documentUri: String
  lateinit var destination: String
}

@InvokeArg
class ProviderArgs { lateinit var authority: String }

@TauriPlugin
class AndroidStoragePlugin(private val activity: Activity) : Plugin(activity) {
  private val maxDepth = 32
  private val maxEntries = 50_000
  private val folders = AppFolders(activity)
  private val io = Executors.newFixedThreadPool(2)

  @Command
  fun pickTree(invoke: Invoke) {
    try {
      val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
      }
      startActivityForResult(invoke, intent, "pickTreeResult")
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open the folder picker")
    }
  }

  @ActivityCallback
  fun pickTreeResult(invoke: Invoke, result: ActivityResult) {
    if (result.resultCode != Activity.RESULT_OK) {
      invoke.resolve()
      return
    }
    try {
      val uri = result.data?.data ?: throw IOException("The folder picker returned no folder")
      persistGrant(uri, result.data?.flags ?: 0)
      val label = displayName(uri)
      invoke.resolve(JSObject().put("kind", "saf-tree").put("uri", uri.toString()).put("label", label))
    } catch (e: Exception) {
      invoke.reject("Could not keep access to that folder. Choose it again: ${e.message ?: "permission was not granted"}")
    }
  }

  @Command
  fun listTree(invoke: Invoke) {
    val args = invoke.parseArgs(TreeArgs::class.java)
    io.execute {
      try {
        folders.requirePersisted(Uri.parse(args.treeUri))
        val entries = JSONArray()
        val count = intArrayOf(0)
        val treeUri = Uri.parse(args.treeUri)
        walkTree(treeUri, DocumentsContract.getTreeDocumentId(treeUri), "", 0, entries, count)
        invoke.resolve(JSObject().put("entries", entries))
      } catch (e: Exception) {
        invoke.reject(folders.accessError(e))
      }
    }
  }

  @Command
  fun copyDocument(invoke: Invoke) {
    val args = invoke.parseArgs(CopyDocumentArgs::class.java)
    io.execute {
      try {
        val uri = Uri.parse(args.uri)
        folders.requirePersisted(uri)
        val destination = folders.safeDestination(args.destination)
        folders.copyUri(uri, destination, args.maxBytes)
        invoke.resolve(JSObject().put("path", destination.absolutePath))
      } catch (e: Exception) {
        invoke.reject(folders.accessError(e))
      }
    }
  }

  @Command
  fun copyDirectory(invoke: Invoke) {
    val args = invoke.parseArgs(CopyDirectoryArgs::class.java)
    io.execute {
      try {
        val treeUri = Uri.parse(args.treeUri)
        folders.requirePersisted(treeUri)
        val directoryUri = Uri.parse(args.documentUri)
        validateDocumentUnderTree(treeUri, directoryUri)
        val destination = folders.safeDestination(args.destination)
        if (!isDirectory(treeUri, directoryUri)) throw IOException("The selected game folder is no longer available")
        copyDirectoryContents(treeUri, directoryUri, destination, 0)
        invoke.resolve(JSObject().put("path", destination.absolutePath))
      } catch (e: Exception) {
        invoke.reject(folders.accessError(e))
      }
    }
  }

  /** Opens the system folder picker at another app's shared folder, so the player allows it once. */
  @Command
  fun pickProvider(invoke: Invoke) {
    val args = invoke.parseArgs(ProviderArgs::class.java)
    try {
      val rootDoc = activity.contentResolver.query(DocumentsContract.buildRootsUri(args.authority),
        arrayOf(DocumentsContract.Root.COLUMN_DOCUMENT_ID), null, null, null)?.use { c ->
        if (c.moveToFirst()) c.getString(0) else null
      } ?: throw IOException("That app doesn't share its folder")
      val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
        putExtra(DocumentsContract.EXTRA_INITIAL_URI, DocumentsContract.buildDocumentUri(args.authority, rootDoc))
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
      }
      startActivityForResult(invoke, intent, "pickProviderResult")
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open the folder picker")
    }
  }

  @ActivityCallback
  fun pickProviderResult(invoke: Invoke, result: ActivityResult) {
    if (result.resultCode != Activity.RESULT_OK) {
      invoke.resolve(JSObject().put("uri", JSONObject.NULL))
      return
    }
    try {
      val uri = result.data?.data ?: throw IOException("The folder picker returned no folder")
      persistGrant(uri, (result.data?.flags ?: 0) or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
      invoke.resolve(JSObject().put("uri", uri.toString()))
    } catch (e: Exception) {
      invoke.reject("Could not keep access to that folder: ${e.message ?: "permission was not granted"}")
    }
  }

  private fun validateDocumentUnderTree(treeUri: Uri, documentUri: Uri) {
    if (treeUri.authority != documentUri.authority || !DocumentsContract.isTreeUri(documentUri)
      || DocumentsContract.getTreeDocumentId(treeUri) != DocumentsContract.getTreeDocumentId(documentUri)) {
      throw SecurityException("The selected game document is outside this storage folder")
    }
  }

  private fun persistGrant(uri: Uri, flags: Int) {
    val takeFlags = flags and (Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
    if (takeFlags and Intent.FLAG_GRANT_READ_URI_PERMISSION == 0) throw SecurityException("Read access was not granted")
    activity.contentResolver.takePersistableUriPermission(uri, takeFlags)
    folders.requirePersisted(uri)
  }

  private fun displayName(treeUri: Uri): String {
    val documentUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, DocumentsContract.getTreeDocumentId(treeUri))
    activity.contentResolver.query(documentUri, arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null)?.use { c ->
      if (c.moveToFirst()) return c.getString(0) ?: documentUri.lastPathSegment ?: "Selected folder"
    }
    throw IOException("The document is missing or its provider is unavailable")
  }

  private fun walkTree(treeUri: Uri, parentId: String, parentPath: String, depth: Int, output: JSONArray, count: IntArray) {
    if (depth > maxDepth) throw IOException("The selected folder is nested too deeply")
    val children = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentId)
    activity.contentResolver.query(children, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID,
      DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE,
      DocumentsContract.Document.COLUMN_SIZE, DocumentsContract.Document.COLUMN_LAST_MODIFIED), null, null, null)?.use { c ->
      while (c.moveToNext()) {
        if (++count[0] > maxEntries) throw IOException("This folder contains too many documents to index")
        val id = c.getString(0) ?: continue
        val name = c.getString(1) ?: "document"
        val mime = c.getString(2)
        val isDirectory = mime == DocumentsContract.Document.MIME_TYPE_DIR
        val relative = if (parentPath.isEmpty()) name else "$parentPath/$name"
        val docUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, id)
        output.put(JSONObject().put("uri", docUri.toString()).put("documentId", id).put("name", name)
          .put("relativePath", relative).put("isDir", isDirectory).put("mimeType", if (isDirectory) JSONObject.NULL else mime)
          .put("size", if (c.isNull(3)) JSONObject.NULL else c.getLong(3))
          .put("modifiedMs", if (c.isNull(4)) JSONObject.NULL else c.getLong(4)))
        if (isDirectory) walkTree(treeUri, id, relative, depth + 1, output, count)
      }
    } ?: throw IOException("The folder provider is unavailable")
  }

  private fun isDirectory(treeUri: Uri, documentUri: Uri): Boolean {
    val docId = DocumentsContract.getDocumentId(documentUri)
    val uri = DocumentsContract.buildDocumentUriUsingTree(treeUri, docId)
    val mime = activity.contentResolver.query(uri, arrayOf(DocumentsContract.Document.COLUMN_MIME_TYPE), null, null, null)?.use {
      if (it.moveToFirst()) it.getString(0) else null
    } ?: throw IOException("The selected game folder is no longer available")
    return mime == DocumentsContract.Document.MIME_TYPE_DIR
  }

  private fun copyDirectoryContents(treeUri: Uri, directoryUri: Uri, destination: File, depth: Int) {
    if (depth > maxDepth) throw IOException("The selected game folder is nested too deeply")
    destination.mkdirs()
    val docId = DocumentsContract.getDocumentId(directoryUri)
    val children = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, docId)
    activity.contentResolver.query(children, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID,
      DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE), null, null, null)?.use { c ->
      while (c.moveToNext()) {
        val childId = c.getString(0) ?: continue
        val name = c.getString(1) ?: continue
        if (name == "." || name == ".." || name.contains('/') || name.contains('\\')) continue
        val childUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, childId)
        val target = folders.safeDestination(File(destination, name).absolutePath)
        if (c.getString(2) == DocumentsContract.Document.MIME_TYPE_DIR) {
          copyDirectoryContents(treeUri, childUri, target, depth + 1)
        } else {
          folders.copyUri(childUri, target)
        }
      }
    } ?: throw IOException("The selected game folder is no longer available")
  }
}
