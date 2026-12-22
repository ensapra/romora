package dev.romora.app;

import com.android.apksig.ApkSigner;
import com.android.apksig.ApkVerifier;
import com.reandroid.arsc.chunk.xml.AndroidManifestBlock;
import java.io.*;
import java.nio.file.*;
import java.security.*;
import java.security.cert.X509Certificate;
import java.util.*;
import java.util.zip.*;

/** Host tests use real binary manifests, dex, APK signatures and stored native libraries. */
public final class ApkSavePatchTest {
    public static void main(String[] args) throws Exception {
        File original = new File(args[0]), output = new File(args[1]);
        KeyStore keys = KeyStore.getInstance("JKS");
        try (InputStream in = new FileInputStream(args[2])) { keys.load(in, "android".toCharArray()); }
        PrivateKey key = (PrivateKey) keys.getKey("androiddebugkey", "android".toCharArray());
        X509Certificate cert = (X509Certificate) keys.getCertificate("androiddebugkey");
        byte[] dex;
        try (ZipFile zip = new ZipFile(original)) { dex = zip.getInputStream(zip.getEntry("assets/romora-save-provider.dex")).readAllBytes(); }
        File unsigned = new File(output + ".fixture-unsigned"), fixture = new File(output + ".fixture.apk");
        try (ZipFile zip = new ZipFile(original); ZipOutputStream out = new ZipOutputStream(new FileOutputStream(unsigned))) {
            for (ZipEntry old : Collections.list(zip.entries())) {
                if (old.getName().startsWith("META-INF/")) continue;
                out.putNextEntry(new ZipEntry(old.getName()));
                zip.getInputStream(old).transferTo(out); out.closeEntry();
            }
            byte[] lib = new byte[32768]; Arrays.fill(lib, (byte) 0x5a);
            ZipEntry nativeLib = new ZipEntry("lib/arm64-v8a/libsave-test.so");
            nativeLib.setMethod(ZipEntry.STORED); nativeLib.setSize(lib.length);
            CRC32 crc = new CRC32(); crc.update(lib); nativeLib.setCrc(crc.getValue());
            out.putNextEntry(nativeLib); out.write(lib); out.closeEntry();
            out.putNextEntry(new ZipEntry("classes9.dex")); out.write(dex); out.closeEntry();
        }
        ApkSigner.SignerConfig signer = new ApkSigner.SignerConfig.Builder("test", key, Collections.singletonList(cert)).build();
        new ApkSigner.Builder(Collections.singletonList(signer)).setInputApk(unsigned).setOutputApk(fixture)
            .setMinSdkVersion(26).setV1SigningEnabled(false).setV2SigningEnabled(true).build().sign();
        ApkSavePatch.patch(fixture, output, dex, "test.romora", Base64.getEncoder().encodeToString(new byte[32]), key, cert);
        require(new ApkVerifier.Builder(output).setMinCheckedPlatformVersion(26).build().verify().isVerified(), "Output signature");
        try (ZipFile before = new ZipFile(fixture); ZipFile after = new ZipFile(output)) {
            require(after.getEntry("classes10.dex") != null, "Multidex numbering");
            for (ZipEntry entry : Collections.list(before.entries())) {
                if (entry.getName().equals("AndroidManifest.xml") || entry.getName().startsWith("META-INF/")) continue;
                require(Arrays.equals(before.getInputStream(entry).readAllBytes(), after.getInputStream(after.getEntry(entry.getName())).readAllBytes()), "Original content: " + entry.getName());
            }
            AndroidManifestBlock manifest = AndroidManifestBlock.load(after.getInputStream(after.getEntry("AndroidManifest.xml")));
            require(manifest.getPackageName().equals("dev.romora.patchtest"), "Package identity preserved");
            boolean providerFound = false;
            for (com.reandroid.arsc.chunk.xml.ResXmlElement provider : manifest.listApplicationElementsByTag("provider")) {
                if (ApkSavePatch.PROVIDER.equals(provider.searchAttributeByResourceId(0x01010003).getValueAsString())) providerFound = true;
            }
            require(providerFound, "Provider registered");
        }
        // Verify actual ZIP data offsets, including a stored native library after compressed entries.
        byte[] archive = Files.readAllBytes(output.toPath());
        for (int i = 0; i + 30 < archive.length; i++) {
            if (u32(archive, i) != 0x04034b50L) continue;
            int name = u16(archive, i + 26), extra = u16(archive, i + 28);
            String path = new String(archive, i + 30, name, java.nio.charset.StandardCharsets.UTF_8);
            if (u16(archive, i + 8) == 0) require((i + 30 + name + extra) % (path.endsWith(".so") ? 16384 : 4) == 0, "ZIP alignment: " + path);
        }
        try { ApkSavePatch.patch(output, new File(output + ".again"), dex, "test.romora", "pin", key, cert); throw new AssertionError("Double patch accepted"); }
        catch (IOException expected) { require(expected.getMessage().contains("already"), "Double patch diagnosis"); }
        byte[] manifest;
        try (ZipFile zip = new ZipFile(fixture)) { manifest = zip.getInputStream(zip.getEntry("AndroidManifest.xml")).readAllBytes(); }
        AndroidManifestBlock legacy = AndroidManifestBlock.load(new ByteArrayInputStream(manifest));
        legacy.setMinSdkVersion(21); legacy.refreshFull();
        AndroidManifestBlock raised = AndroidManifestBlock.load(new ByteArrayInputStream(ApkSavePatch.manifest(new ByteArrayInputStream(legacy.getBytes()), "test.romora")));
        require(raised.getMinSdkVersion() == 26, "Patched APK enforces provider minimum SDK");
        AndroidManifestBlock shared = AndroidManifestBlock.load(new ByteArrayInputStream(manifest));
        shared.getManifestElement().getOrCreateAndroidAttribute("sharedUserId", 0x0101000b).setValueAsString("test.shared"); shared.refreshFull();
        try { ApkSavePatch.manifest(new ByteArrayInputStream(shared.getBytes()), "test.romora"); throw new AssertionError("Shared user accepted"); } catch (IOException expected) { }
        // ARMSX2 uses a v3-only signer covering API 33+, matching its declared minSdk.
        // Verification must respect that range while still rejecting unsigned input.
        File modernUnsigned = new File(output + ".modern-unsigned"), modern = new File(output + ".modern.apk"), modernPatched = new File(output + ".modern-patched.apk");
        try (ZipFile zip = new ZipFile(original); ZipOutputStream out = new ZipOutputStream(new FileOutputStream(modernUnsigned))) {
            for (ZipEntry old : Collections.list(zip.entries())) {
                if (old.getName().startsWith("META-INF/")) continue;
                out.putNextEntry(new ZipEntry(old.getName()));
                if (old.getName().equals("AndroidManifest.xml")) {
                    AndroidManifestBlock newer = AndroidManifestBlock.load(zip.getInputStream(old));
                    newer.setMinSdkVersion(33); newer.refreshFull(); out.write(newer.getBytes());
                } else zip.getInputStream(old).transferTo(out);
                out.closeEntry();
            }
        }
        ApkSigner.SignerConfig modernSigner = new ApkSigner.SignerConfig.Builder("test-modern", key, Collections.singletonList(cert)).setMinSdkVersion(33).build();
        new ApkSigner.Builder(Collections.singletonList(modernSigner)).setInputApk(modernUnsigned).setOutputApk(modern)
            .setMinSdkVersion(33).setV1SigningEnabled(false).setV2SigningEnabled(false).setV3SigningEnabled(true).build().sign();
        require(new ApkVerifier.Builder(modern).build().verify().isVerified(), "Modern source signature");
        require(!new ApkVerifier.Builder(modern).setMinCheckedPlatformVersion(26).build().verify().isVerified(), "Fixture reproduces incompatible API override");
        ApkSavePatch.patch(modern, modernPatched, dex, "test.romora", "pin", key, cert);
        require(new ApkVerifier.Builder(modernPatched).build().verify().isVerified(), "Modern patched signature");
        try (ZipFile zip = new ZipFile(modernPatched)) {
            require(AndroidManifestBlock.load(zip.getInputStream(zip.getEntry("AndroidManifest.xml"))).getMinSdkVersion() == 33, "Higher minimum SDK preserved");
        }
        try { ApkSavePatch.patch(modernUnsigned, modernPatched, dex, "test.romora", "pin", key, cert); throw new AssertionError("Unsigned source accepted"); }
        catch (IOException expected) { require(expected.getMessage().contains("signature"), "Unsigned source rejected"); }
        modernUnsigned.delete(); modern.delete(); modernPatched.delete();
        unsigned.delete(); fixture.delete();
        System.out.println("PASS: signatures including minSdk33/v3-only input, unsigned rejection, provider registration, original dex/resources/native bytes, multidex, 16 KB alignment, double-patch and shared-user rejection; provider dex=" + dex.length + " bytes");
    }
    private static void require(boolean condition, String detail) { if (!condition) throw new AssertionError(detail); }
    private static int u16(byte[] b, int i) { return (b[i] & 255) | ((b[i + 1] & 255) << 8); }
    private static long u32(byte[] b, int i) { return Integer.toUnsignedLong(u16(b, i) | (u16(b, i + 2) << 16)); }
}
