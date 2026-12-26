// Wide art for small tiles. The pictures are up to 4K, and a page of tiles would keep them all in
// memory (a handheld runs out), so each is drawn once at tile size and the large one let go. One at
// a time: the tiles never hold up the rest of the page.
import { firstPicture, isWallpaper } from "./firstPicture";

const WIDTH = 480, HEIGHT = 360;
const kept = new Map<string, HTMLCanvasElement | null>();
let line: Promise<void> = Promise.resolve();

function shrink(image: HTMLImageElement): HTMLCanvasElement {
  const canvas = document.createElement("canvas");
  canvas.width = WIDTH;
  canvas.height = HEIGHT;
  // Filled, never stretched; what is cut off comes mostly from the foot, as faces are higher up.
  const scale = Math.max(WIDTH / image.naturalWidth, HEIGHT / image.naturalHeight);
  const w = image.naturalWidth * scale, h = image.naturalHeight * scale;
  const context = canvas.getContext("2d");
  if (context) {
    context.imageSmoothingQuality = "high";
    context.drawImage(image, (WIDTH - w) / 2, (HEIGHT - h) / 4, w, h);
  }
  return canvas;
}

/** The first of `urls` that is wide art, at tile size (null when none is). Returns how to stop. */
export function tileArt(urls: string[], found: (art: HTMLCanvasElement | null) => void, src: (url: string) => string): () => void {
  const key = urls.join("\n");
  const known = kept.get(key);
  if (known !== undefined) {
    found(known);
    return () => {};
  }
  let stop = () => {};
  let active = true;
  line = line.then(() => new Promise<void>((done) => {
    if (!active) return done();
    let image: HTMLImageElement | undefined;
    const end = firstPicture(urls, (i) => isWallpaper(i) && !!(image = i), (url) => {
      const art = url && image ? shrink(image) : null;
      // One that failed may only be offline: it is looked for again next time.
      if (art) kept.set(key, art);
      found(art);
      done();
    }, src);
    stop = () => { end(); done(); };
  }));
  return () => { active = false; stop(); };
}
