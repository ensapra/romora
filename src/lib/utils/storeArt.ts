// Store pictures, fetched from where they live each time they're shown (the webview's own cache
// aside); none are bundled or kept by Romora. With none found, the tile keeps its placeholder.
import type { StoreItem } from "$lib/api/api";

/** Where an entry's app icon may be, best first: the one Android shows for the app
 * (`deviceIcon`, a PNG data URL), the one its Addon gives, then the icons Addons' places. */
export function appIconUrls(item: StoreItem, deviceIcon?: string | null): string[] {
  const own = deviceIcon?.startsWith("data:image/png;base64,") ? [deviceIcon] : [];
  return [...own, ...[item.art, ...(item.icons ?? [])].filter((u): u is string => !!u && /^https:\/\//.test(u))];
}
