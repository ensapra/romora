package dev.romora.app

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.io.InterruptedIOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors

@InvokeArg
class TreeArgs {
  lateinit var treeUri: String
}

@InvokeArg
class CopyDocumentArgs {
  lateinit var uri: String
  lateinit var destination: String
  var jobId: String? = null
  var maxBytes: Long? = null
}

@InvokeArg
class CopyDirectoryArgs {
  lateinit var treeUri: String
  lateinit var documentUri: String
  lateinit var destination: String
  var jobId: String? = null
}

@InvokeArg
class CancelCopyArgs { lateinit var jobId: String }

@InvokeArg
class ProviderArgs { lateinit var authority: String }

@InvokeArg
class MirrorArgs {
  lateinit var treeUri: String
  lateinit var subpath: String
  lateinit var local: String
  lateinit var direction: String
  /** Push only: paths below `subpath` to delete in the app first, files before their folders. */
  var remove: Array<String> = arrayOf()
}

@TauriPlugin
class AndroidStoragePlugin(private val activity: Activity) : Plugin(activity) {
  private val maxDepth = 32
  private val maxEntries = 50_000
  private val io = Executors.newFixedThreadPool(2)
  private val cancelledCopies = ConcurrentHashMap.newKeySet<String>()

  @Command
  fun cancelCopy(invoke: Invoke) {
    val args = invoke.parseArgs(CancelCopyArgs::class.java)
    cancelledCopies.add(args.jobId)
    invoke.resolve()
  }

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
      val label = displayName(uri) ?: "Selected folder"
      invoke.resolve(JSObject().put("kind", "saf-tree").put("uri", uri.toString()).put("label", label))
    } catch (e: Exception) {
      invoke.reject("Could not keep access to that folder. Choose it again: ${e.message ?: "permission was not granted"}")
    }
  }

  @Command
  fun pickFiles(invoke: Invoke) {
    try {
      val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
        addCategory(Intent.CATEGORY_OPENABLE)
        type = "*/*"
        putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
      }
      startActivityForResult(invoke, intent, "pickFilesResult")
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open the file picker")
    }
  }

  @Command
  fun pickImage(invoke: Invoke) {
    try {
      val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
        addCategory(Intent.CATEGORY_OPENABLE)
        type = "image/*"
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
      }
      startActivityForResult(invoke, intent, "pickImageResult")
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not open the image picker")
    }
  }

  @ActivityCallback
  fun pickImageResult(invoke: Invoke, result: ActivityResult) {
    if (result.resultCode != Activity.RESULT_OK) {
      invoke.resolve()
      return
    }
    try {
      val data = result.data ?: throw IOException("The image picker returned no image")
      val uri = data.data ?: throw IOException("The image picker returned no image")
      persistGrant(uri, data.flags)
      val (name, mime, size) = metadata(uri)
      invoke.resolve(JSObject().put("kind", "saf-file").put("uri", uri.toString()).put("name", name)
        .put("mimeType", mime).put("size", size))
    } catch (e: Exception) {
      invoke.reject("Could not keep access to the selected image: ${e.message ?: "permission was not granted"}")
    }
  }

  @Command
  fun managedRoot(invoke: Invoke) {
    try {
      val root = File(activity.filesDir, "romora-imports").canonicalFile
      if (!root.exists() && !root.mkdirs()) throw IOException("Could not create Romora's private import folder")
      invoke.resolve(JSObject().put("path", root.absolutePath))
    } catch (e: Exception) {
      invoke.reject(e.message ?: "Could not access Romora's private storage")
    }
  }

  @ActivityCallback
  fun pickFilesResult(invoke: Invoke, result: ActivityResult) {
    if (result.resultCode != Activity.RESULT_OK) {
      invoke.resolve(JSObject().put("files", JSArray()))
      return
    }
    try {
      val data = result.data ?: throw IOException("The file picker returned no files")
      val uris = mutableListOf<Uri>()
      data.data?.let { uris.add(it) }
      data.clipData?.let { clip ->
        uris.clear()
        for (i in 0 until clip.itemCount) clip.getItemAt(i).uri?.let(uris::add)
      }
      val files = uris.distinct().map { uri ->
        persistGrant(uri, data.flags)
        val (name, mime, size) = metadata(uri)
        JSObject().put("kind", "saf-file").put("uri", uri.toString()).put("name", name)
          .put("mimeType", mime).put("size", size)
      }
      invoke.resolve(JSObject().put("files", JSArray.from(files.toTypedArray())))
    } catch (e: Exception) {
      invoke.reject("Could not keep access to the selected files: ${e.message ?: "permission was not granted"}")
    }
  }

  @Command
  fun treeStatus(invoke: Invoke) {
    val args = invoke.parseArgs(TreeArgs::class.java)
    io.execute {
      try {
        val uri = Uri.parse(args.treeUri)
        requirePersisted(uri)
        val rootUri = DocumentsContract.buildDocumentUriUsingTree(uri, DocumentsContract.getTreeDocumentId(uri))
        activity.contentResolver.query(rootUri, arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID), null, null, null)?.use { cursor ->
          if (!cursor.moveToFirst()) throw IOException("The folder is unavailable")
        } ?: throw IOException("The folder is unavailable")
        invoke.resolve(JSObject().put("available", true).put("message", JSONObject.NULL))
      } catch (e: Exception) {
        invoke.resolve(JSObject().put("available", false).put("message", accessError(e)))
      }
    }
  }

  @Command
  fun listTree(invoke: Invoke) {
    val args = invoke.parseArgs(TreeArgs::class.java)
    io.execute {
      try {
        requirePersisted(Uri.parse(args.treeUri))
        val entries = JSONArray()
        val count = intArrayOf(0)
        val treeUri = Uri.parse(args.treeUri)
        walkTree(treeUri, DocumentsContract.getTreeDocumentId(treeUri), "", 0, entries, count)
        invoke.resolve(JSObject().put("entries", entries))
      } catch (e: Exception) {
        invoke.reject(accessError(e))
      }
    }
  }

  @Command
  fun copyDocument(invoke: Invoke) {
    val args = invoke.parseArgs(CopyDocumentArgs::class.java)
    io.execute {
      try {
        val uri = Uri.parse(args.uri)
        requirePersisted(uri)
        val destination = safeDestination(args.destination)
        copyUri(uri, destination, args.jobId, args.maxBytes)
        args.jobId?.let(cancelledCopies::remove)
        invoke.resolve(JSObject().put("path", destination.absolutePath))
      } catch (e: Exception) {
        invoke.reject(if (e.message == "cancelled") "cancelled" else accessError(e))
        args.jobId?.let(cancelledCopies::remove)
      }
    }
  }

  @Command
  fun copyDirectory(invoke: Invoke) {
    val args = invoke.parseArgs(CopyDirectoryArgs::class.java)
    io.execute {
      try {
        val treeUri = Uri.parse(args.treeUri)
        requirePersisted(treeUri)
        val directoryUri = Uri.parse(args.documentUri)
        validateDocumentUnderTree(treeUri, directoryUri)
        val destination = safeDestination(args.destination)
        if (!isDirectory(treeUri, directoryUri)) throw IOException("The selected game folder is no longer available")
        copyDirectoryContents(treeUri, directoryUri, destination, 0, args.jobId)
        args.jobId?.let(cancelledCopies::remove)
        invoke.resolve(JSObject().put("path", destination.absolutePath))
      } catch (e: Exception) {
        invoke.reject(if (e.message == "cancelled") "cancelled" else accessError(e))
        args.jobId?.let(cancelledCopies::remove)
      }
    }
  }

  /** The folder grant Romora holds for another app's shared folder (its DocumentsProvider), if any. */
  @Command
  fun providerAccess(invoke: Invoke) {
    val args = invoke.parseArgs(ProviderArgs::class.java)
    val held = activity.contentResolver.persistedUriPermissions.firstOrNull { p ->
      p.isReadPermission && p.isWritePermission && p.uri.authority == args.authority && DocumentsContract.isTreeUri(p.uri)
    }
    invoke.resolve(JSObject().put("uri", held?.uri?.toString() ?: JSONObject.NULL))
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

  /**
   * Keeps a private copy of a folder inside another app's shared folder in step with it.
   * pull: files there that are newer (or missing here) are copied here with their times.
   * push: files here that are newer than there (or missing there) are written there.
   * Nothing is ever deleted on either side.
   */
  @Command
  fun mirrorProvider(invoke: Invoke) {
    val args = invoke.parseArgs(MirrorArgs::class.java)
    io.execute {
      try {
        val tree = Uri.parse(args.treeUri)
        val patched = PatchedApps.isTree(activity, tree)
        if (!patched) requirePersisted(tree)
        val local = safeDestination(args.local)
        val parts = args.subpath.split('/').filter { it.isNotEmpty() }
        if (parts.any { it == "." || it == ".." || it.contains('\\') }) throw SecurityException("Unsafe folder path")
        var docId = DocumentsContract.getTreeDocumentId(tree)
        val count = intArrayOf(0)
        for (part in parts) {
          docId = childId(tree, docId, part) ?: if (args.direction == "push") {
            DocumentsContract.createDocument(activity.contentResolver,
              DocumentsContract.buildDocumentUriUsingTree(tree, docId), DocumentsContract.Document.MIME_TYPE_DIR, part)
              ?.let { DocumentsContract.getDocumentId(it) } ?: throw IOException("Could not create $part")
          } else {
            if (patched && local.exists() && !local.deleteRecursively()) throw IOException("Could not remove the stale save snapshot")
            invoke.resolve(JSObject().put("files", 0)); return@execute
          }
        }
        if (args.direction == "push") for (path in args.remove) removeInApp(tree, docId, path)
        val files = if (args.direction == "push") pushTree(tree, docId, local, 0, count, patched, patched && canSwap(tree)) else pullTree(tree, docId, local, 0, count, patched)
        invoke.resolve(JSObject().put("files", files))
      } catch (e: Exception) {
        invoke.reject(accessError(e))
      }
    }
  }

  private data class Child(val id: String, val name: String, val dir: Boolean, val modified: Long, val size: Long)

  private fun children(tree: Uri, parentId: String, count: IntArray): List<Child> {
    val out = mutableListOf<Child>()
    activity.contentResolver.query(DocumentsContract.buildChildDocumentsUriUsingTree(tree, parentId),
      arrayOf(DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME,
        DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_LAST_MODIFIED,
        DocumentsContract.Document.COLUMN_SIZE), null, null, null)?.use { c ->
      while (c.moveToNext()) {
        if (++count[0] > maxEntries) throw IOException("This folder holds too many files to sync")
        val id = c.getString(0) ?: continue
        val name = c.getString(1) ?: continue
        if (name == "." || name == ".." || name.contains('/') || name.contains('\\')) continue
        out.add(Child(id, name, c.getString(2) == DocumentsContract.Document.MIME_TYPE_DIR, if (c.isNull(3)) 0L else c.getLong(3), if (c.isNull(4)) -1L else c.getLong(4)))
      }
    } ?: throw IOException("The app's folder is unavailable")
    return out
  }

  private fun childId(tree: Uri, parentId: String, name: String): String? =
    children(tree, parentId, intArrayOf(0)).firstOrNull { it.name == name }?.id

  private fun pullTree(tree: Uri, docId: String, local: File, depth: Int, count: IntArray, refresh: Boolean = false): Int {
    if (depth > maxDepth) throw IOException("The folder is nested too deeply")
    var copied = 0
    val remote = children(tree, docId, count)
    if (refresh) {
      // Prune removed snapshot files, without recopying unchanged save trees every ten seconds.
      val names = remote.map { it.name }.toSet()
      for (old in local.listFiles() ?: emptyArray()) {
        if (old.name !in names && !old.deleteRecursively()) throw IOException("Could not remove a stale snapshot file")
      }
    }
    for (child in remote) {
      val target = File(local, child.name)
      if (refresh && target.exists() && target.isDirectory != child.dir && !target.deleteRecursively()) throw IOException("Could not refresh the snapshot file type")
      if (child.dir) {
        if (refresh && !target.exists() && !target.mkdirs()) throw IOException("Could not create the save snapshot folder")
        copied += pullTree(tree, child.id, target, depth + 1, count, refresh)
      } else if (!target.exists() || (if (refresh) child.modified != target.lastModified() || child.size != target.length() else child.modified > target.lastModified())) {
        copyUri(DocumentsContract.buildDocumentUriUsingTree(tree, child.id), target, null)
        if (child.modified > 0) target.setLastModified(child.modified)
        copied++
      }
    }
    return copied
  }

  private fun pushTree(tree: Uri, docId: String, local: File, depth: Int, count: IntArray, force: Boolean, swap: Boolean): Int {
    if (depth > maxDepth) throw IOException("The folder is nested too deeply")
    val there = children(tree, docId, count).associateBy { it.name }
    var written = 0
    for (file in local.listFiles() ?: emptyArray()) {
      val name = file.name
      if (name.startsWith(".") || name.endsWith(".part")) continue
      val existing = there[name]
      if (file.isDirectory) {
        val dirId = existing?.takeIf { it.dir }?.id ?: DocumentsContract.createDocument(activity.contentResolver,
          DocumentsContract.buildDocumentUriUsingTree(tree, docId), DocumentsContract.Document.MIME_TYPE_DIR, name)
          ?.let { DocumentsContract.getDocumentId(it) } ?: throw IOException("Could not create $name")
        written += pushTree(tree, dirId, file, depth + 1, count, force, swap)
      } else if (file.isFile && (force || existing == null || file.lastModified() > existing.modified)) {
        if (existing?.dir == true) continue
        // Each file whole or not at all, also when Android ends Romora halfway. Where the app
        // can't swap one file for another it is written straight over the old one.
        if (swap) {
          swapIn(tree, docId, file)
          written++
          continue
        }
        val uri = existing?.let { DocumentsContract.buildDocumentUriUsingTree(tree, it.id) }
          ?: DocumentsContract.createDocument(activity.contentResolver,
            DocumentsContract.buildDocumentUriUsingTree(tree, docId), "application/octet-stream", name)
          ?: throw IOException("Could not create $name")
        activity.contentResolver.openOutputStream(uri, "wt")?.use { out -> file.inputStream().use { it.copyTo(out) } }
          ?: throw IOException("Could not write $name")
        written++
      }
    }
    return written
  }

  /** Whether the app's save bridge can swap one file for another (since 0.1.2). It refuses the empty name; an older one doesn't know the call. */
  private fun canSwap(tree: Uri): Boolean =
    try {
      DocumentsContract.renameDocument(activity.contentResolver, DocumentsContract.buildDocumentUriUsingTree(tree, "files"), "")
      false
    } catch (e: SecurityException) {
      true
    } catch (e: Exception) {
      false
    }

  /** Writes `file` beside its place in the app's folder, then renames it into place. */
  private fun swapIn(tree: Uri, docId: String, file: File) {
    val resolver = activity.contentResolver
    val temporary = DocumentsContract.createDocument(resolver, DocumentsContract.buildDocumentUriUsingTree(tree, docId),
      "application/octet-stream", ".${file.name}.romora-tmp") ?: throw IOException("Could not create ${file.name}")
    try {
      val target = resolver.openFileDescriptor(temporary, "rwt") ?: throw IOException("Could not write ${file.name}")
      ParcelFileDescriptor.AutoCloseOutputStream(target).use { out ->
        file.inputStream().use { it.copyTo(out) }
        out.fd.sync()
      }
      if (metadata(temporary).third != file.length()) throw IOException("Could not write all of ${file.name}")
      DocumentsContract.renameDocument(resolver, temporary, file.name) ?: throw IOException("Could not replace ${file.name}")
    } catch (e: Exception) {
      runCatching { DocumentsContract.deleteDocument(resolver, temporary) }
      throw e
    }
  }

  /**
   * Deletes one file Romora removed from its copy on purpose (it has a backup), or a folder that
   * is empty by now. Anything else stays; a file already gone is fine.
   */
  private fun removeInApp(tree: Uri, rootId: String, path: String) {
    val parts = path.split('/')
    if (parts.any { it.isEmpty() || it == "." || it == ".." || it.contains('\\') }) throw SecurityException("Unsafe save path")
    var child: Child? = null
    for (part in parts) {
      if (child?.dir == false) return
      child = children(tree, child?.id ?: rootId, intArrayOf(0)).firstOrNull { it.name == part } ?: return
    }
    val found = child ?: return
    if (found.dir && children(tree, found.id, intArrayOf(0)).isNotEmpty()) return
    val deleted = try {
      DocumentsContract.deleteDocument(activity.contentResolver, DocumentsContract.buildDocumentUriUsingTree(tree, found.id))
    } catch (e: UnsupportedOperationException) {
      throw IOException("this app can't take another playthrough's save yet. Install it again from Romora, then press Play")
    }
    if (!deleted) throw IOException("the save of the playthrough you left could not be removed from the app")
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
    requirePersisted(uri)
  }

  private fun requirePersisted(uri: Uri) {
    val held = activity.contentResolver.persistedUriPermissions.any { permission ->
      if (!permission.isReadPermission) return@any false
      if (permission.uri == uri) return@any true
      if (!DocumentsContract.isTreeUri(permission.uri) || !DocumentsContract.isTreeUri(uri)) return@any false
      val rootId = runCatching { DocumentsContract.getTreeDocumentId(permission.uri) }.getOrNull() ?: return@any false
      val requestedRootId = runCatching { DocumentsContract.getTreeDocumentId(uri) }.getOrNull() ?: return@any false
      permission.uri.authority == uri.authority && requestedRootId == rootId
    }
    if (!held) throw SecurityException("Folder access was revoked")
  }

  private fun displayName(uri: Uri): String? {
    val documentUri = if (DocumentsContract.isTreeUri(uri)) {
      DocumentsContract.buildDocumentUriUsingTree(uri, DocumentsContract.getTreeDocumentId(uri))
    } else uri
    return metadata(documentUri).first
  }

  private fun metadata(uri: Uri): Triple<String, String?, Long?> {
    activity.contentResolver.query(uri, arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME,
      DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_SIZE), null, null, null)?.use { c ->
      if (c.moveToFirst()) {
        val name = c.getString(0) ?: uri.lastPathSegment ?: "document"
        val mime = c.getString(1)?.takeUnless { it == "vnd.android.document/directory" }
        val size = if (c.isNull(2)) null else c.getLong(2)
        return Triple(name, mime, size)
      }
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

  private fun copyDirectoryContents(treeUri: Uri, directoryUri: Uri, destination: File, depth: Int, jobId: String?) {
    if (depth > maxDepth) throw IOException("The selected game folder is nested too deeply")
    checkCopy(jobId)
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
        val target = safeDestination(File(destination, name).absolutePath)
        if (c.getString(2) == DocumentsContract.Document.MIME_TYPE_DIR) {
          copyDirectoryContents(treeUri, childUri, target, depth + 1, jobId)
        } else {
          copyUri(childUri, target, jobId)
        }
      }
    } ?: throw IOException("The selected game folder is no longer available")
  }

  private fun safeDestination(path: String): File {
    val root = activity.filesDir.canonicalFile
    val output = File(path).canonicalFile
    val prefix = root.absolutePath + File.separator
    if (!output.absolutePath.startsWith(prefix)) {
      throw SecurityException("Imports can only be copied to Romora's private storage")
    }
    return output
  }

  private fun copyUri(uri: Uri, destination: File, jobId: String?, maxBytes: Long? = null) {
    val parent = destination.parentFile ?: throw IOException("Invalid destination")
    if (!parent.exists() && !parent.mkdirs()) throw IOException("Could not create the import folder")
    val temporary = File(destination.absolutePath + ".part")
    val totalBytes = runCatching { metadata(uri).third ?: 0L }.getOrDefault(0L)
    var copiedBytes = 0L
    var lastProgress = 0L
    val input = activity.contentResolver.openInputStream(uri) ?: throw IOException("The document was removed or access was revoked")
    try {
      input.use { source -> FileOutputStream(temporary).use { target ->
        val buffer = ByteArray(1024 * 1024)
        while (true) {
          checkCopy(jobId)
          val count = source.read(buffer)
          if (count < 0) break
          if (maxBytes != null && copiedBytes + count > maxBytes) throw IOException("Artwork exceeds the 8 MB limit.")
          target.write(buffer, 0, count)
          copiedBytes += count
          val now = System.currentTimeMillis()
          if (jobId != null && (now - lastProgress >= 200 || (totalBytes > 0 && copiedBytes >= totalBytes))) {
            lastProgress = now
            trigger("copy-progress", JSObject().put("jobId", jobId).put("received", copiedBytes).put("total", totalBytes))
          }
        }
        target.fd.sync()
      } }
      if (destination.exists() && !destination.delete()) throw IOException("Could not replace the staged document")
      if (!temporary.renameTo(destination)) throw IOException("Could not finish copying the document")
    } catch (e: Exception) {
      temporary.delete()
      throw e
    }
  }

  private fun checkCopy(jobId: String?) {
    if (jobId != null && cancelledCopies.contains(jobId)) throw InterruptedIOException("cancelled")
  }

  private fun accessError(e: Exception): String {
    val message = e.message ?: "the storage provider is unavailable"
    return if (e is SecurityException || message.contains("permission", true) || message.contains("revoked", true)) {
      "Storage access was revoked or the SD card was removed. Choose the folder or files again."
    } else message
  }
}
