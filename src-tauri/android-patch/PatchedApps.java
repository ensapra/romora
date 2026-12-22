package dev.romora.app;

import android.content.Context;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.Build;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import java.io.File;
import java.security.*;
import java.security.cert.X509Certificate;

/** Per-app non-exportable keys preserve signature isolation between patched apps. */
public final class PatchedApps {
    private static final String ALIAS = "romora-apk-save-bridge-v1";
    private static KeyStore keys() throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore"); store.load(null); return store;
    }
    private static String alias(String pkg) { return ALIAS + "." + pkg; }
    private static synchronized KeyStore identity(String pkg) throws Exception {
        KeyStore store = keys();
        if (!store.containsAlias(alias(pkg))) {
            KeyPairGenerator generator = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_RSA, "AndroidKeyStore");
            generator.initialize(new KeyGenParameterSpec.Builder(alias(pkg), KeyProperties.PURPOSE_SIGN | KeyProperties.PURPOSE_VERIFY)
                .setKeySize(2048).setDigests(KeyProperties.DIGEST_SHA256, KeyProperties.DIGEST_SHA512)
                .setSignaturePaddings(KeyProperties.SIGNATURE_PADDING_RSA_PKCS1).build());
            generator.generateKeyPair();
        }
        return store;
    }
    @SuppressWarnings("deprecation")
    public static boolean signedHere(Context context, String pkg) {
        try {
            KeyStore store = keys();
            if (!store.containsAlias(alias(pkg))) return false;
            byte[] expected = store.getCertificate(alias(pkg)).getEncoded();
            PackageInfo info = context.getPackageManager().getPackageInfo(pkg,
                Build.VERSION.SDK_INT >= 28 ? PackageManager.GET_SIGNING_CERTIFICATES : PackageManager.GET_SIGNATURES);
            android.content.pm.Signature[] signatures = Build.VERSION.SDK_INT >= 28 ? info.signingInfo.getApkContentsSigners() : info.signatures;
            return signatures.length == 1 && MessageDigest.isEqual(expected, signatures[0].toByteArray());
        } catch (Exception e) { return false; }
    }
    public static Uri tree(Context context, String pkg) {
        if (Build.VERSION.SDK_INT < 26 || !signedHere(context, pkg)) return null;
        String authority = pkg + ".romora.saves";
        android.content.pm.ProviderInfo provider = context.getPackageManager().resolveContentProvider(authority, 0);
        if (provider == null || !provider.packageName.equals(pkg) || !provider.name.equals(ApkSavePatch.PROVIDER)) return null;
        return android.provider.DocumentsContract.buildTreeDocumentUri(authority, "root");
    }
    public static boolean isTree(Context context, Uri uri) {
        String authority = uri.getAuthority();
        if (authority == null || !authority.endsWith(".romora.saves")) return false;
        return uri.equals(tree(context, authority.substring(0, authority.length() - ".romora.saves".length())));
    }
    @SuppressWarnings("deprecation")
    public static synchronized File patch(Context context, File input) throws Exception {
        if (Build.VERSION.SDK_INT < 26) throw new IllegalStateException("Save patching needs Android 8 or later");
        PackageManager pm = context.getPackageManager();
        PackageInfo archive = pm.getPackageArchiveInfo(input.getPath(), 0);
        if (archive == null) throw new IllegalArgumentException("Could not read the APK");
        try {
            pm.getPackageInfo(archive.packageName, 0);
            if (!signedHere(context, archive.packageName)) throw new IllegalStateException("An official or differently signed copy is installed. Back up its saves and remove it yourself before installing a patched copy.");
        } catch (PackageManager.NameNotFoundException absent) { /* Fresh install. */ }
        PackageInfo owner = pm.getPackageInfo(context.getPackageName(), Build.VERSION.SDK_INT >= 28 ? PackageManager.GET_SIGNING_CERTIFICATES : PackageManager.GET_SIGNATURES);
        android.content.pm.Signature[] ownerSigners = Build.VERSION.SDK_INT >= 28 ? owner.signingInfo.getApkContentsSigners() : owner.signatures;
        if (ownerSigners.length != 1) throw new IllegalStateException("Save patching requires a single Romora signer");
        String pin = android.util.Base64.encodeToString(MessageDigest.getInstance("SHA-256").digest(ownerSigners[0].toByteArray()), android.util.Base64.NO_WRAP);
        KeyStore store = identity(archive.packageName);
        File output = new File(context.getCacheDir(), "patched-" + archive.packageName + ".apk");
        byte[] dex;
        try (java.io.InputStream in = context.getAssets().open("romora-save-provider.dex")) {
            java.io.ByteArrayOutputStream bytes = new java.io.ByteArrayOutputStream();
            byte[] buffer = new byte[8192];
            for (int n; (n = in.read(buffer)) != -1;) bytes.write(buffer, 0, n);
            dex = bytes.toByteArray();
        }
        ApkSavePatch.patch(input, output, dex, context.getPackageName(), pin,
            (PrivateKey) store.getKey(alias(archive.packageName), null), (X509Certificate) store.getCertificate(alias(archive.packageName)));
        return output;
    }
}
