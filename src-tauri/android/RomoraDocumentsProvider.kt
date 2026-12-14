package dev.romora.app

import android.database.Cursor
import android.database.MatrixCursor
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract.Document
import android.provider.DocumentsContract.Root
import android.provider.DocumentsProvider
import android.webkit.MimeTypeMap
import java.io.File
import java.io.FileNotFoundException

/**
 * Romora's own folders (games, saves, BIOS...) in Android's Files app and file pickers, so the
 * player can copy, move, rename and delete files there like on a computer. Only the folders in
 * [FOLDERS] inside Romora's app storage are shown, never the rest of it (settings, sign-ins,
 * caches). A document id is the path relative to the app storage, e.g. `roms/snes/Game.sfc`.
 * Android only lets the system's Files app and pickers in (MANAGE_DOCUMENTS, see the manifest).
 */
class RomoraDocumentsProvider : DocumentsProvider() {
  companion object {
    const val ROOT = "romora"
    /** Romora's own folders, in the order they show. */
    val FOLDERS = listOf("roms", "imported-games", "saves", "bios", "shortcuts")

    private val ROOT_COLUMNS = arrayOf(Root.COLUMN_ROOT_ID, Root.COLUMN_FLAGS, Root.COLUMN_TITLE, Root.COLUMN_DOCUMENT_ID, Root.COLUMN_ICON)
    private val DOC_COLUMNS = arrayOf(
      Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE,
      Document.COLUMN_FLAGS, Document.COLUMN_SIZE, Document.COLUMN_LAST_MODIFIED,
    )

    fun authority(packageName: String) = "$packageName.documents"
  }

  private lateinit var base: File

  override fun onCreate(): Boolean {
    base = context!!.dataDir
    return true
  }

  /** The file for a document id, refused when it lies outside Romora's folders. */
  private fun fileOf(id: String): File {
    if (id == ROOT) return base
    val file = File(base, id).canonicalFile
    val top = FOLDERS.map { File(base, it).canonicalFile }.firstOrNull { file == it || file.path.startsWith(it.path + File.separator) }
    if (top == null) throw FileNotFoundException("Not one of Romora's folders: $id")
    return file
  }

  private fun idOf(file: File): String = file.canonicalFile.relativeTo(base.canonicalFile).path

  private fun isTop(file: File) = file.parentFile?.canonicalFile == base.canonicalFile

  override fun queryRoots(projection: Array<out String>?): Cursor =
    MatrixCursor(projection ?: ROOT_COLUMNS).apply {
      newRow().add(Root.COLUMN_ROOT_ID, ROOT)
        .add(Root.COLUMN_FLAGS, Root.FLAG_SUPPORTS_CREATE or Root.FLAG_SUPPORTS_IS_CHILD or Root.FLAG_LOCAL_ONLY)
        .add(Root.COLUMN_TITLE, "Romora")
        .add(Root.COLUMN_DOCUMENT_ID, ROOT)
        .add(Root.COLUMN_ICON, context!!.applicationInfo.icon)
    }

  private fun MatrixCursor.addFile(id: String, file: File) {
    val dir = id == ROOT || file.isDirectory
    var flags = 0
    if (id != ROOT) {
      if (dir) flags = flags or Document.FLAG_DIR_SUPPORTS_CREATE else flags = flags or Document.FLAG_SUPPORTS_WRITE
      // Romora's own folders stay; what is inside them is the player's.
      if (!isTop(file)) {
        flags = flags or Document.FLAG_SUPPORTS_DELETE or Document.FLAG_SUPPORTS_RENAME or Document.FLAG_SUPPORTS_MOVE
      }
    }
    newRow().add(Document.COLUMN_DOCUMENT_ID, id)
      .add(Document.COLUMN_DISPLAY_NAME, if (id == ROOT) "Romora" else file.name)
      .add(Document.COLUMN_MIME_TYPE, if (dir) Document.MIME_TYPE_DIR else mimeOf(file.name))
      .add(Document.COLUMN_FLAGS, flags)
      .add(Document.COLUMN_SIZE, if (dir) null else file.length())
      .add(Document.COLUMN_LAST_MODIFIED, if (id == ROOT) null else file.lastModified())
  }

  private fun mimeOf(name: String): String =
    MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase()) ?: "application/octet-stream"

  override fun queryDocument(documentId: String, projection: Array<out String>?): Cursor =
    MatrixCursor(projection ?: DOC_COLUMNS).apply { addFile(documentId, fileOf(documentId)) }

  override fun queryChildDocuments(parentDocumentId: String, projection: Array<out String>?, sortOrder: String?): Cursor {
    val cursor = MatrixCursor(projection ?: DOC_COLUMNS)
    if (parentDocumentId == ROOT) {
      for (name in FOLDERS) File(base, name).takeIf { it.isDirectory }?.let { cursor.addFile(name, it) }
    } else {
      fileOf(parentDocumentId).listFiles()?.sortedBy { it.name.lowercase() }?.forEach { cursor.addFile(idOf(it), it) }
    }
    return cursor
  }

  override fun openDocument(documentId: String, mode: String, signal: CancellationSignal?): ParcelFileDescriptor {
    val file = fileOf(documentId)
    if (file.isDirectory) throw FileNotFoundException("$documentId is a folder")
    return ParcelFileDescriptor.open(file, ParcelFileDescriptor.parseMode(mode))
  }

  override fun isChildDocument(parentDocumentId: String, documentId: String): Boolean {
    if (parentDocumentId == ROOT) return true
    return try {
      val parent = fileOf(parentDocumentId)
      fileOf(documentId).path.startsWith(parent.path + File.separator)
    } catch (e: FileNotFoundException) {
      false
    }
  }

  /** A name not taken yet in `dir`: "Game.sfc", then "Game (1).sfc". */
  private fun freeName(dir: File, name: String): File {
    val clean = name.replace('/', '_').trim().ifEmpty { "Untitled" }
    var file = File(dir, clean)
    val stem = clean.substringBeforeLast('.')
    val ext = clean.substringAfterLast('.', "").let { if (it.isEmpty() || it == clean) "" else ".$it" }
    var n = 1
    while (file.exists()) file = File(dir, "$stem (${n++})$ext")
    return file
  }

  override fun createDocument(parentDocumentId: String, mimeType: String, displayName: String): String {
    val dir = fileOf(parentDocumentId)
    if (parentDocumentId == ROOT) throw FileNotFoundException("Add files inside one of Romora's folders")
    val file = freeName(dir, displayName)
    val made = if (mimeType == Document.MIME_TYPE_DIR) file.mkdir() else file.createNewFile()
    if (!made) throw FileNotFoundException("Could not create $displayName")
    return idOf(file)
  }

  override fun deleteDocument(documentId: String) {
    val file = fileOf(documentId)
    if (documentId == ROOT || isTop(file)) throw FileNotFoundException("Romora's own folders can't be deleted")
    if (!file.deleteRecursively()) throw FileNotFoundException("Could not delete $documentId")
  }

  override fun renameDocument(documentId: String, displayName: String): String {
    val file = fileOf(documentId)
    if (documentId == ROOT || isTop(file)) throw FileNotFoundException("Romora's own folders can't be renamed")
    val target = freeName(file.parentFile!!, displayName)
    if (!file.renameTo(target)) throw FileNotFoundException("Could not rename $documentId")
    return idOf(target)
  }

  override fun moveDocument(sourceDocumentId: String, sourceParentDocumentId: String, targetParentDocumentId: String): String {
    val file = fileOf(sourceDocumentId)
    if (isTop(file) || targetParentDocumentId == ROOT) throw FileNotFoundException("Move files between Romora's folders")
    val target = freeName(fileOf(targetParentDocumentId), file.name)
    if (!file.renameTo(target)) throw FileNotFoundException("Could not move $sourceDocumentId")
    return idOf(target)
  }
}
