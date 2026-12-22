package dev.romora.app;

import com.android.apksig.ApkSigner;
import com.android.apksig.ApkVerifier;
import com.reandroid.arsc.chunk.xml.AndroidManifestBlock;
import com.reandroid.arsc.chunk.xml.ResXmlElement;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.security.PrivateKey;
import java.security.cert.X509Certificate;
import java.util.*;
import java.util.zip.*;

/** Streaming APK rewrite: only the manifest, a new dex, and a caller pin are added/changed. */
public final class ApkSavePatch {
    public static final String PROVIDER = "dev.romora.savebridge.SaveProvider";
    public static final String OWNER = "assets/romora-save-owner";

    static byte[] manifest(InputStream input, String owner) throws IOException {
        AndroidManifestBlock doc = AndroidManifestBlock.load(input);
        ResXmlElement root = doc.getManifestElement();
        if (root.searchAttributeByResourceId(0x0101000b) != null || root.searchAttributeByName("split") != null)
            throw new IOException("Split APKs and shared-user apps are not supported by save patching");
        ResXmlElement application = doc.getApplicationElement();
        if (application == null) throw new IOException("APK has no application");
        Integer minimum = doc.getMinSdkVersion();
        if (minimum == null || minimum < 26) doc.setMinSdkVersion(26);
        String pkg = doc.getPackageName();
        if (pkg == null || !pkg.matches("[A-Za-z0-9_]+(\\.[A-Za-z0-9_]+)+") || pkg.equals(owner)) throw new IOException("Invalid patch target");
        Iterator<ResXmlElement> providers = application.getElements("provider");
        while (providers.hasNext()) {
            ResXmlElement provider = providers.next();
            if (provider.searchAttributeByResourceId(0x01010018) != null &&
                Arrays.asList(provider.searchAttributeByResourceId(0x01010018).getValueAsString().split(";")).contains(pkg + ".romora.saves"))
                throw new IOException("APK already declares the save bridge authority");
        }
        ResXmlElement provider = application.newElement("provider");
        provider.getOrCreateAndroidAttribute("name", 0x01010003).setValueAsString(PROVIDER);
        provider.getOrCreateAndroidAttribute("authorities", 0x01010018).setValueAsString(pkg + ".romora.saves");
        provider.getOrCreateAndroidAttribute("exported", 0x01010010).setValueAsBoolean(true);
        provider.getOrCreateAndroidAttribute("grantUriPermissions", 0x0101001b).setValueAsBoolean(false);
        // Make the caller visible to the provider on Android 11+.
        root.getOrCreateElement("queries").newElement("package")
            .getOrCreateAndroidAttribute("name", 0x01010003).setValueAsString(owner);
        doc.refreshFull();
        return doc.getBytes();
    }

    public static void patch(File input, File output, byte[] dex, String owner, String pin,
                             PrivateKey key, X509Certificate certificate) throws Exception {
        // Verify the source over its declared Android support range. Forcing API 26
        // rejects valid newer APKs whose v3 signer starts at their higher minSdk.
        if (!new ApkVerifier.Builder(input).build().verify().isVerified())
            throw new IOException("The downloaded APK signature could not be verified");
        File unsigned = new File(output.getPath() + ".unsigned");
        try {
            rewrite(input, unsigned, dex, owner, pin);
            ApkSigner.SignerConfig signer = new ApkSigner.SignerConfig.Builder("romora-save-bridge", key, Collections.singletonList(certificate)).build();
            new ApkSigner.Builder(Collections.singletonList(signer)).setInputApk(unsigned).setOutputApk(output)
                .setMinSdkVersion(26).setV1SigningEnabled(false).setV2SigningEnabled(true)
                .setV3SigningEnabled(true).setV4SigningEnabled(false).setOtherSignersSignaturesPreserved(false)
                .setAlignmentPreserved(true).setLibraryPageAlignmentBytes(16384).build().sign();
            ApkVerifier.Result verified = new ApkVerifier.Builder(output).setMinCheckedPlatformVersion(26).build().verify();
            if (!verified.isVerified() || !verified.getSignerCertificates().equals(Collections.singletonList(certificate)))
                throw new IOException("Patched APK signature verification failed");
        } catch (Exception e) { output.delete(); throw e; }
        finally { unsigned.delete(); }
    }

    static void rewrite(File input, File output, byte[] dex, String owner, String pin) throws IOException {
        try (ZipFile zip = new ZipFile(input); CountedStream counter = new CountedStream(new FileOutputStream(output));
             ZipOutputStream out = new ZipOutputStream(counter)) {
            if (zip.getEntry(OWNER) != null) throw new IOException("APK already contains a save bridge");
            int nextDex = 1;
            Set<String> names = new HashSet<>();
            Enumeration<? extends ZipEntry> entries = zip.entries();
            while (entries.hasMoreElements()) {
                ZipEntry entry = entries.nextElement();
                String name = entry.getName();
                if (!names.add(name)) throw new IOException("Duplicate APK entry: " + name);
                if (name.matches("classes[0-9]*\\.dex")) {
                    String number = name.substring(7, name.length() - 4);
                    nextDex = Math.max(nextDex, (number.isEmpty() ? 1 : Integer.parseInt(number)) + 1);
                }
                // Re-sign normally; Android still verifies the resulting APK against our own key.
                if (name.toUpperCase(Locale.ROOT).startsWith("META-INF/") &&
                    (name.toUpperCase(Locale.ROOT).matches(".*\\.(SF|RSA|DSA|EC)$") || name.equalsIgnoreCase("META-INF/MANIFEST.MF"))) continue;
                try (InputStream in = zip.getInputStream(entry)) {
                    if (name.equals("AndroidManifest.xml")) add(out, counter, name, manifest(in, owner));
                    else {
                        ZipEntry copy = new ZipEntry(name);
                        copy.setMethod(entry.getMethod());
                        if (entry.getMethod() == ZipEntry.STORED) {
                            copy.setSize(entry.getSize()); copy.setCrc(entry.getCrc());
                            align(copy, counter.count, name.startsWith("lib/") && name.endsWith(".so") ? 16384 : 4);
                        }
                        out.putNextEntry(copy);
                        byte[] buffer = new byte[65536];
                        for (int n; (n = in.read(buffer)) != -1;) out.write(buffer, 0, n);
                        out.closeEntry();
                    }
                }
            }
            if (!names.contains("AndroidManifest.xml")) throw new IOException("Missing APK manifest");
            add(out, counter, nextDex == 1 ? "classes.dex" : "classes" + nextDex + ".dex", dex);
            add(out, counter, OWNER, (owner + "\n" + pin + "\n").getBytes(StandardCharsets.UTF_8));
        }
    }

    private static void add(ZipOutputStream out, CountedStream counter, String name, byte[] bytes) throws IOException {
        ZipEntry entry = new ZipEntry(name);
        entry.setMethod(ZipEntry.STORED); entry.setSize(bytes.length);
        CRC32 crc = new CRC32(); crc.update(bytes); entry.setCrc(crc.getValue());
        align(entry, counter.count, 4);
        out.putNextEntry(entry); out.write(bytes); out.closeEntry();
    }

    private static void align(ZipEntry entry, long offset, int alignment) {
        int padding = (int) ((alignment - (offset + 30 + entry.getName().getBytes(StandardCharsets.UTF_8).length) % alignment) % alignment);
        if (padding == 0) return;
        if (padding < 4) padding += alignment;
        byte[] extra = new byte[padding];
        extra[0] = (byte) 0xfe; extra[1] = (byte) 0xca;
        extra[2] = (byte) (padding - 4); extra[3] = (byte) ((padding - 4) >> 8);
        entry.setExtra(extra);
    }

    private static final class CountedStream extends FilterOutputStream {
        long count;
        CountedStream(OutputStream out) { super(out); }
        @Override public void write(int b) throws IOException { out.write(b); count++; }
        @Override public void write(byte[] b, int off, int len) throws IOException { out.write(b, off, len); count += len; }
    }
}
