package dev.romora.app

import android.content.Context
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import java.io.File
import java.io.FileOutputStream
import java.io.IOException

/**
 * Files in other apps' folders, reached through their document providers. Needs no screen: the
 * background save check uses it too (AppSaves.kt).
 */
class AppFolders(private val context: Context) {
  private val maxDepth = 32
  private val maxEntries = 50_000

  /**
   * Keeps a private copy of a folder inside another app's shared folder in step with it.
   * pull: files there that are newer (or missing here) are copied here with their times.
   * push: files here that are newer than there (or missing there) are written there.
   * Nothing is ever deleted on either side.
   */
  fun mirror(treeUri: String, subpath: String, localPath: String, direction: String, remove: List<String>): Int {
    val tree = Uri.parse(treeUri)
    val patched = PatchedApps.isTree(context, tree)
    if (!patched) requirePersisted(tree)
    val local = safeDestination(localPath)
    val parts = subpath.split('/').filter { it.isNotEmpty() }
    if (parts.any { it == "." || it == ".." || it.contains('\\') }) throw SecurityException("Unsafe folder path")
    val push = direction == "push"
    var docId = DocumentsContract.getTreeDocumentId(tree)
    val count = intArrayOf(0)
    for (part in parts) {
      docId = childId(tree, docId, part) ?: if (push) {
        DocumentsContract.createDocument(context.contentResolver,
          DocumentsContract.buildDocumentUriUsingTree(tree, docId), DocumentsContract.Document.MIME_TYPE_DIR, part)
          ?.let { DocumentsContract.getDocumentId(it) } ?: throw IOException("Could not create $part")
      } else {
        if (patched && local.exists() && !local.deleteRecursively()) throw IOException("Could not remove the stale save snapshot")
        return 0
      }
    }
    if (!push) return pullTree(tree, docId, local, 0, count, patched)
    for (path in remove) removeInApp(tree, docId, path)
    return pushTree(tree, docId, local, 0, count, patched, patched && canSwap(tree))
  }

  private data class Child(val id: String, val name: String, val dir: Boolean, val modified: Long, val size: Long)

  private fun children(tree: Uri, parentId: String, count: IntArray): List<Child> {
    val out = mutableListOf<Child>()
    context.contentResolver.query(DocumentsContract.buildChildDocumentsUriUsingTree(tree, parentId),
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
        copyUri(DocumentsContract.buildDocumentUriUsingTree(tree, child.id), target)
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
        val dirId = existing?.takeIf { it.dir }?.id ?: DocumentsContract.createDocument(context.contentResolver,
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
          ?: DocumentsContract.createDocument(context.contentResolver,
            DocumentsContract.buildDocumentUriUsingTree(tree, docId), "application/octet-stream", name)
          ?: throw IOException("Could not create $name")
        context.contentResolver.openOutputStream(uri, "wt")?.use { out -> file.inputStream().use { it.copyTo(out) } }
          ?: throw IOException("Could not write $name")
        written++
      }
    }
    return written
  }

  /** Whether the app's save bridge can swap one file for another (since 0.1.2). It refuses the empty name; an older one doesn't know the call. */
  private fun canSwap(tree: Uri): Boolean =
    try {
      DocumentsContract.renameDocument(context.contentResolver, DocumentsContract.buildDocumentUriUsingTree(tree, "files"), "")
      false
    } catch (e: SecurityException) {
      true
    } catch (e: Exception) {
      false
    }

  /** The size the app gives for a document; null when it doesn't say. */
  private fun sizeOf(uri: Uri): Long? =
    context.contentResolver.query(uri, arrayOf(DocumentsContract.Document.COLUMN_SIZE), null, null, null)?.use { c ->
      if (c.moveToFirst() && !c.isNull(0)) c.getLong(0) else null
    }

  /** Writes `file` beside its place in the app's folder, then renames it into place. */
  private fun swapIn(tree: Uri, docId: String, file: File) {
    val resolver = context.contentResolver
    val temporary = DocumentsContract.createDocument(resolver, DocumentsContract.buildDocumentUriUsingTree(tree, docId),
      "application/octet-stream", ".${file.name}.romora-tmp") ?: throw IOException("Could not create ${file.name}")
    try {
      val target = resolver.openFileDescriptor(temporary, "rwt") ?: throw IOException("Could not write ${file.name}")
      ParcelFileDescriptor.AutoCloseOutputStream(target).use { out ->
        file.inputStream().use { it.copyTo(out) }
        out.fd.sync()
      }
      if (sizeOf(temporary) != file.length()) throw IOException("Could not write all of ${file.name}")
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
      DocumentsContract.deleteDocument(context.contentResolver, DocumentsContract.buildDocumentUriUsingTree(tree, found.id))
    } catch (e: UnsupportedOperationException) {
      throw IOException("this app can't take another playthrough's save yet. Install it again from Romora, then press Play")
    }
    if (!deleted) throw IOException("the save of the playthrough you left could not be removed from the app")
  }

  fun requirePersisted(uri: Uri) {
    val held = context.contentResolver.persistedUriPermissions.any { permission ->
      if (!permission.isReadPermission) return@any false
      if (permission.uri == uri) return@any true
      if (!DocumentsContract.isTreeUri(permission.uri) || !DocumentsContract.isTreeUri(uri)) return@any false
      val rootId = runCatching { DocumentsContract.getTreeDocumentId(permission.uri) }.getOrNull() ?: return@any false
      val requestedRootId = runCatching { DocumentsContract.getTreeDocumentId(uri) }.getOrNull() ?: return@any false
      permission.uri.authority == uri.authority && requestedRootId == rootId
    }
    if (!held) throw SecurityException("Folder access was revoked")
  }

  fun safeDestination(path: String): File {
    val root = context.filesDir.canonicalFile
    val output = File(path).canonicalFile
    val prefix = root.absolutePath + File.separator
    if (!output.absolutePath.startsWith(prefix)) {
      throw SecurityException("Imports can only be copied to Romora's private storage")
    }
    return output
  }

  fun copyUri(uri: Uri, destination: File, maxBytes: Long? = null) {
    val parent = destination.parentFile ?: throw IOException("Invalid destination")
    if (!parent.exists() && !parent.mkdirs()) throw IOException("Could not create the import folder")
    val temporary = File(destination.absolutePath + ".part")
    var copiedBytes = 0L
    val input = context.contentResolver.openInputStream(uri) ?: throw IOException("The document was removed or access was revoked")
    try {
      input.use { source -> FileOutputStream(temporary).use { target ->
        val buffer = ByteArray(1024 * 1024)
        while (true) {
          val count = source.read(buffer)
          if (count < 0) break
          if (maxBytes != null && copiedBytes + count > maxBytes) throw IOException("Artwork exceeds the 8 MB limit.")
          target.write(buffer, 0, count)
          copiedBytes += count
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

  fun accessError(e: Exception): String {
    val message = e.message ?: "the storage provider is unavailable"
    return if (e is SecurityException || message.contains("permission", true) || message.contains("revoked", true)) {
      "Storage access was revoked or the SD card was removed. Choose the folder or files again."
    } else message
  }
}
