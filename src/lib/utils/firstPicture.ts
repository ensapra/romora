/** Finds the first of `urls` that loads and `fits`, trying them in order, and answers it (or null).
 * Returns how to stop looking. */
export function firstPicture(
  urls: string[],
  fits: (image: HTMLImageElement) => boolean,
  found: (url: string | null) => void,
  src: (url: string) => string = (url) => url,
): () => void {
  let active = true;
  let image: HTMLImageElement | undefined;
  let attempt = 0;
  const next = () => {
    if (!active) return;
    const url = urls[attempt++];
    if (!url) return found(null);
    const img = (image = new Image());
    img.onload = () => {
      if (!active) return;
      if (fits(img)) found(url);
      else next();
    };
    img.onerror = next;
    img.src = src(url);
  };
  next();
  return () => {
    active = false;
    if (image) image.onload = image.onerror = null;
  };
}

/** Big and wide enough to fill a screen. */
export const isWallpaper = (i: { naturalWidth: number; naturalHeight: number }) => i.naturalWidth >= 960 && i.naturalWidth / i.naturalHeight >= 1.4;
