package dev.romora.savebridge;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.Signature;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.Binder;
import android.os.Build;
import android.os.Bundle;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract;
import java.io.File;
import java.io.FileNotFoundException;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;

/** Small, dependency-free document protocol endpoint. No hooks, service or game-code changes. */
public final class SaveProvider extends ContentProvider {
    private String owner;
    private byte[] certificate;
    private static final String[] COLUMNS = {"document_id", "_display_name", "mime_type", "_size", "last_modified", "flags"};

    @Override public boolean onCreate() {
        try (java.io.InputStream in = getContext().getAssets().open("romora-save-owner")) {
            java.io.BufferedReader reader = new java.io.BufferedReader(new java.io.InputStreamReader(in, StandardCharsets.UTF_8));
            owner = reader.readLine();
            certificate = android.util.Base64.decode(reader.readLine(), android.util.Base64.NO_WRAP);
            return certificate.length == 32;
        } catch (Exception e) { return false; }
    }

    @SuppressWarnings("deprecation")
    private void authorize() {
        if (owner == null || certificate == null) throw new SecurityException("Save bridge is not configured");
        try {
            PackageInfo info = getContext().getPackageManager().getPackageInfo(owner,
                Build.VERSION.SDK_INT >= 28 ? PackageManager.GET_SIGNING_CERTIFICATES : PackageManager.GET_SIGNATURES);
            if (info.applicationInfo.uid != Binder.getCallingUid()) throw new SecurityException("Only Romora may access saves");
            Signature[] signatures = Build.VERSION.SDK_INT >= 28 ? info.signingInfo.getApkContentsSigners() : info.signatures;
            for (Signature signature : signatures) {
                if (MessageDigest.isEqual(certificate, MessageDigest.getInstance("SHA-256").digest(signature.toByteArray()))) return;
            }
        } catch (PackageManager.NameNotFoundException | java.security.NoSuchAlgorithmException e) {
            throw new SecurityException("Romora identity is unavailable", e);
        }
        throw new SecurityException("Romora signing certificate changed");
    }

    private File root(String kind) throws FileNotFoundException {
        File file;
        if (kind.equals("data")) file = getContext().getDataDir();
        else if (kind.equals("files")) file = getContext().getExternalFilesDir(null);
        else throw new FileNotFoundException("Unknown save root");
        if (file == null) throw new FileNotFoundException("Save storage unavailable");
        return file;
    }

    private File file(String id) throws FileNotFoundException {
        String[] parts = id.split("/", 2);
        File base = root(parts[0]);
        try {
            File target = parts.length == 1 ? base : new File(base, parts[1]);
            String canonical = target.getCanonicalPath();
            String start = base.getCanonicalPath();
            if (!canonical.equals(start) && !canonical.startsWith(start + File.separator)) throw new SecurityException("Save path escapes its root");
            // Do not follow symlinks, including links inside the allowed root.
            File current = target.getAbsoluteFile();
            while (!current.equals(base.getAbsoluteFile())) {
                if (java.nio.file.Files.isSymbolicLink(current.toPath())) throw new SecurityException("Save symlinks are not supported");
                current = current.getParentFile();
                if (current == null) throw new SecurityException("Invalid save path");
            }
            return target;
        } catch (java.io.IOException e) { throw new FileNotFoundException(e.toString()); }
    }

    private void row(MatrixCursor cursor, String id, File file) {
        MatrixCursor.RowBuilder row = cursor.newRow();
        for (String column : cursor.getColumnNames()) {
            Object value = null;
            switch (column) {
                case "document_id": value = id; break;
                case "_display_name": value = id.equals("root") ? "Saves" : file.getName(); break;
                case "mime_type": value = id.equals("root") || file.isDirectory() ? DocumentsContract.Document.MIME_TYPE_DIR : "application/octet-stream"; break;
                case "_size": value = file == null ? 0L : file.length(); break;
                case "last_modified": value = file == null ? 0L : file.lastModified(); break;
                case "flags": value = file != null && file.isDirectory() ? DocumentsContract.Document.FLAG_DIR_SUPPORTS_CREATE : DocumentsContract.Document.FLAG_SUPPORTS_WRITE | DocumentsContract.Document.FLAG_SUPPORTS_DELETE; break;
            }
            row.add(value);
        }
    }

    @Override public Cursor query(Uri uri, String[] projection, String selection, String[] args, String order) {
        authorize();
        MatrixCursor result = new MatrixCursor(projection == null ? COLUMNS : projection);
        String id = DocumentsContract.getDocumentId(uri);
        try {
            if (uri.getLastPathSegment().equals("children")) {
                if (id.equals("root")) {
                    // Stable synthetic names are independent of device paths and Android user IDs.
                    for (String kind : new String[]{"data", "files"}) {
                        File base = root(kind);
                        MatrixCursor.RowBuilder row = result.newRow();
                        for (String c : result.getColumnNames()) row.add(c.equals("document_id") || c.equals("_display_name") ? kind : c.equals("mime_type") ? DocumentsContract.Document.MIME_TYPE_DIR : 0L);
                    }
                } else {
                    File[] children = file(id).listFiles();
                    if (children != null) for (File child : children) {
                        String childId = id + "/" + child.getName();
                        if (!java.nio.file.Files.isSymbolicLink(child.toPath())) row(result, childId, file(childId));
                    }
                }
            } else if (id.equals("root")) row(result, id, null);
            else { File target = file(id); if (target.exists()) row(result, id, target); }
            return result;
        } catch (FileNotFoundException e) { throw new IllegalArgumentException(e); }
    }

    @Override public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        authorize();
        File target = file(DocumentsContract.getDocumentId(uri));
        if (target.isDirectory()) throw new FileNotFoundException("Not a save file");
        return ParcelFileDescriptor.open(target, ParcelFileDescriptor.parseMode(mode));
    }

    /** Deletes one save file, or an empty folder below a save root. Never a folder with anything in it. */
    private void delete(Uri uri) {
        if (uri == null || !uri.getAuthority().equals(getContext().getPackageName() + ".romora.saves")) throw new SecurityException("Invalid save authority");
        String id = DocumentsContract.getDocumentId(uri);
        if (id.indexOf('/') < 0) throw new SecurityException("A save root can't be deleted");
        try {
            File target = file(id);
            if (target.getCanonicalFile().equals(root(id.split("/", 2)[0]).getCanonicalFile())) throw new SecurityException("A save root can't be deleted");
            // File.delete refuses a folder that isn't empty.
            if (target.exists() && !target.delete()) throw new IllegalArgumentException("Could not delete the save");
        } catch (java.io.IOException e) { throw new IllegalArgumentException(e); }
    }

    /**
     * Gives a save file another name in its folder, over the file that has it: in one step, so the
     * app never finds half a save.
     */
    private Bundle rename(Uri uri, String name) {
        if (uri == null || !uri.getAuthority().equals(getContext().getPackageName() + ".romora.saves")) throw new SecurityException("Invalid save authority");
        if (name == null || name.isEmpty() || name.equals(".") || name.equals("..") || name.contains("/") || name.contains("\\")) throw new SecurityException("Invalid save name");
        String id = DocumentsContract.getDocumentId(uri);
        int slash = id.lastIndexOf('/');
        if (slash < 0) throw new SecurityException("A save root can't be renamed");
        String renamed = id.substring(0, slash + 1) + name;
        try {
            File from = file(id), to = file(renamed);
            if (!from.isFile() || to.isDirectory() || !from.renameTo(to)) throw new IllegalArgumentException("Could not rename the save");
        } catch (FileNotFoundException e) { throw new IllegalArgumentException(e); }
        Bundle result = new Bundle();
        result.putParcelable("uri", DocumentsContract.buildDocumentUriUsingTree(uri, renamed));
        return result;
    }

    @Override public Bundle call(String method, String arg, Bundle extras) {
        authorize();
        if ("android:deleteDocument".equals(method)) { delete(extras.<Uri>getParcelable("uri")); return null; }
        if ("android:renameDocument".equals(method)) return rename(extras.<Uri>getParcelable("uri"), extras.getString("_display_name"));
        if (!"android:createDocument".equals(method)) throw new UnsupportedOperationException(method);
        Uri parent = extras.getParcelable("uri");
        String name = extras.getString("_display_name");
        if (name == null || name.isEmpty() || name.equals(".") || name.equals("..") || name.contains("/") || name.contains("\\")) throw new SecurityException("Invalid save name");
        if (parent == null || !parent.getAuthority().equals(getContext().getPackageName() + ".romora.saves")) throw new SecurityException("Invalid save authority");
        String id = DocumentsContract.getDocumentId(parent) + "/" + name;
        try {
            File target = file(id);
            boolean dir = DocumentsContract.Document.MIME_TYPE_DIR.equals(extras.getString("mime_type"));
            if (!target.exists() && !(dir ? target.mkdirs() : target.createNewFile())) throw new java.io.IOException("Could not create save");
            if (target.isDirectory() != dir) throw new java.io.IOException("Save file type differs");
            Bundle result = new Bundle();
            result.putParcelable("uri", DocumentsContract.buildDocumentUriUsingTree(parent, id));
            return result;
        } catch (java.io.IOException e) { throw new IllegalArgumentException(e); }
    }

    @Override public String getType(Uri uri) { authorize(); return "application/octet-stream"; }
    @Override public Uri insert(Uri uri, ContentValues values) { throw new UnsupportedOperationException(); }
    @Override public int update(Uri uri, ContentValues values, String s, String[] a) { throw new UnsupportedOperationException(); }
    @Override public int delete(Uri uri, String s, String[] a) { throw new UnsupportedOperationException(); }
}
