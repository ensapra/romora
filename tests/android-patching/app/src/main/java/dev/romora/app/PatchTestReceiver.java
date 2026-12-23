package dev.romora.app;

import android.content.*;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.util.Log;
import java.io.*;
import java.nio.charset.StandardCharsets;

/** Test-only shell endpoint. Never included in Romora's production APK. */
public final class PatchTestReceiver extends BroadcastReceiver {
    @Override public void onReceive(Context context, Intent intent) {
        PendingResult pending = goAsync();
        new Thread(() -> {
            try {
                String action = intent.getStringExtra("operation");
                if (action.equals("patch")) {
                    File output = PatchedApps.patch(context, new File(context.getExternalFilesDir(null), "input.apk"));
                    // Keep the result private; the disposable debug host exposes it to the
                    // test runner through run-as, without depending on external FUSE access.
                    java.nio.file.Files.move(output.toPath(), new File(context.getFilesDir(), "patched.apk").toPath(), java.nio.file.StandardCopyOption.REPLACE_EXISTING);
                } else {
                    Uri tree = PatchedApps.tree(context, intent.getStringExtra("package"));
                    if (tree == null) throw new IOException("No authenticated save bridge");
                    String path = intent.getStringExtra("subpath");
                    String id = "root";
                    Uri uri = null;
                    String[] parts = path.split("/");
                    for (int i = 0; i < parts.length; i++) {
                        String name = parts[i];
                        String child = find(context, tree, id, name);
                        if (child == null) {
                            if (action.equals("check")) throw new IOException("Save missing after APK update");
                            uri = DocumentsContract.createDocument(context.getContentResolver(), DocumentsContract.buildDocumentUriUsingTree(tree, id),
                                i == parts.length - 1 ? "application/octet-stream" : DocumentsContract.Document.MIME_TYPE_DIR, name);
                            if (uri == null) throw new IOException("Create failed: " + name);
                            child = DocumentsContract.getDocumentId(uri);
                        }
                        id = child;
                    }
                    uri = DocumentsContract.buildDocumentUriUsingTree(tree, id);
                    if (!action.equals("check")) {
                        try (OutputStream out = context.getContentResolver().openOutputStream(uri, "wt")) { out.write("romora-save-roundtrip".getBytes(StandardCharsets.UTF_8)); }
                    }
                    try (InputStream in = context.getContentResolver().openInputStream(uri)) {
                        byte[] bytes = new byte[128]; int n = in.read(bytes);
                        if (!new String(bytes, 0, n, StandardCharsets.UTF_8).equals("romora-save-roundtrip")) throw new IOException("Save content differs");
                    }
                    if (action.equals("roundtrip")) {
                        try {
                            context.getContentResolver().openInputStream(DocumentsContract.buildDocumentUriUsingTree(tree, "data/../escaped"));
                            throw new AssertionError("Traversal accepted");
                        } catch (SecurityException expected) { }
                        // Only the one file named goes: never a folder that still holds something.
                        Uri folder = DocumentsContract.buildDocumentUriUsingTree(tree, id.substring(0, id.lastIndexOf('/')));
                        try {
                            DocumentsContract.deleteDocument(context.getContentResolver(), folder);
                            throw new AssertionError("Deleted a folder with saves");
                        } catch (IllegalArgumentException | SecurityException expected) { }
                        Uri extra = DocumentsContract.createDocument(context.getContentResolver(), folder, "application/octet-stream", "romora-delete-test");
                        if (!DocumentsContract.deleteDocument(context.getContentResolver(), extra)) throw new IOException("Delete failed");
                        if (find(context, tree, DocumentsContract.getDocumentId(folder), "romora-delete-test") != null) throw new IOException("The deleted save is still there");
                        if (find(context, tree, DocumentsContract.getDocumentId(folder), parts[parts.length - 1]) == null) throw new IOException("Another save was deleted");
                        // A new save takes the old one's place in one step.
                        try {
                            DocumentsContract.renameDocument(context.getContentResolver(), folder, "");
                            throw new AssertionError("Accepted an empty name");
                        } catch (SecurityException expected) { }
                        try (OutputStream out = context.getContentResolver().openOutputStream(uri, "wt")) { out.write("older".getBytes(StandardCharsets.UTF_8)); }
                        Uri fresh = DocumentsContract.createDocument(context.getContentResolver(), folder, "application/octet-stream", ".romora-swap-test");
                        try (OutputStream out = context.getContentResolver().openOutputStream(fresh, "wt")) { out.write("romora-save-roundtrip".getBytes(StandardCharsets.UTF_8)); }
                        if (DocumentsContract.renameDocument(context.getContentResolver(), fresh, parts[parts.length - 1]) == null) throw new IOException("Rename failed");
                        try (InputStream in = context.getContentResolver().openInputStream(uri)) {
                            byte[] bytes = new byte[128]; int n = in.read(bytes);
                            if (!new String(bytes, 0, n, StandardCharsets.UTF_8).equals("romora-save-roundtrip")) throw new IOException("The save was not replaced");
                        }
                        if (find(context, tree, DocumentsContract.getDocumentId(folder), ".romora-swap-test") != null) throw new IOException("The new save is still under its first name");
                    }
                }
                Log.i("RomoraPatchTest", "PASS " + action);
            } catch (Throwable e) { Log.e("RomoraPatchTest", "FAIL " + intent.getStringExtra("operation"), e); }
            finally { pending.finish(); }
        }).start();
    }
    private static String find(Context context, Uri tree, String parent, String name) {
        try (android.database.Cursor cursor = context.getContentResolver().query(DocumentsContract.buildChildDocumentsUriUsingTree(tree, parent),
            new String[]{"document_id", "_display_name"}, null, null, null)) {
            while (cursor != null && cursor.moveToNext()) if (name.equals(cursor.getString(1))) return cursor.getString(0);
            return null;
        }
    }
}
