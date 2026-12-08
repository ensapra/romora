// Android's versionCode for a Romora version. Android only installs an update over the app when its
// versionCode is higher, so every release must get a bigger number than the one before:
//   10,000,000 + major * 1,000,000 + minor * 10,000 + patch * 100 + (beta N, or 99 for the stable release)
// 0.1.0-beta.1 = 10,010,001 < 0.1.0-beta.2 < 0.1.0 = 10,010,099 < 0.1.1-beta.1 = 10,010,101.
// The 10,000,000 base keeps it above every code Tauri's default formula gave the old 0.1.x
// releases (at most 1,037), so those installs update without uninstalling.
// Limits: minor and patch below 100, beta up to 98; the result stays under Google Play's 2.1 billion.
export function androidVersionCode(version) {
  const m = /^(\d+)\.(\d+)\.(\d+)(?:-beta\.(\d+))?$/.exec(version);
  if (!m) throw new Error(`Not a Romora version: ${version}`);
  const [major, minor, patch] = [m[1], m[2], m[3]].map(Number);
  const beta = m[4] === undefined ? 99 : Number(m[4]);
  if (minor > 99 || patch > 99 || (m[4] !== undefined && (beta < 1 || beta > 98)) || major > 200) throw new Error(`Version out of range for Android's versionCode: ${version}`);
  return 10_000_000 + major * 1_000_000 + minor * 10_000 + patch * 100 + beta;
}
