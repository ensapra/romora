// The cover of a game on its card (Library, Home): fetched once the card comes near view, asked for
// again when artwork changes, and never the same broken picture twice.
import { onMount, untrack } from "svelte";
import { api, picture, type Game } from "$lib/api/api";
import { art, coverSrc } from "./artwork.svelte";
import { boxartUrls } from "./coverUrls.svelte";
import { prefs } from "./prefs.svelte";

/** Covers fetched this session, so switching tabs never flashes the letter. */
const fetched = new Map<string, string>();
/** The shapes of those seen, so a card drawn anew has its size before its picture has loaded. */
const shapes = new Map<string, number>();

/** The cover of the card `el`. Call it while the card is set up. */
export function cardCover(game: () => Game, el: () => HTMLElement) {
  const id = $derived(game().id);
  let found = $state(fetched.get(game().id) ?? null);
  let broken = $state<string[]>([]);
  let near = $state(false);
  /** The server and the player's own cover were asked; Addons' box art is next. */
  let asked = $state(false);
  let retries = $state(0);
  /** The picture's width / height, once loaded. */
  let natural = $state<number | null>(shapes.get(game().id) ?? null);

  const usable = (src: string | null) => !!src && !broken.includes(src);
  const own = $derived([found, coverSrc(game().cover)].find(usable) ?? null);
  const src = $derived(own ?? (asked ? (boxartUrls(game().platform, game().name).map(picture).find(usable) ?? null) : null));

  onMount(() => {
    const watch = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) return;
      near = true;
      watch.disconnect();
    }, { rootMargin: "300px" });
    watch.observe(el());
    return () => watch.disconnect();
  });

  // A cover already kept is shown as it is. Asked again when settings may prefer another source, and
  // once more when the picture turns out broken.
  const since = art.version;
  $effect(() => {
    const again = art.version !== since || retries > 0;
    if (!near) return;
    if (!untrack(game).has_cover || (!again && untrack(() => own))) return void (asked = true);
    let current = true;
    const forGame = id;
    void api.gameCover(forGame, "small").then((path) => {
      const got = coverSrc(path);
      if (got) fetched.set(forGame, got);
      if (!current) return;
      if (got) found = got;
      broken = [];
    }, () => {}).finally(() => { if (current) asked = true; });
    return () => void (current = false);
  });

  return {
    get src() { return src; },
    /** The card's shape under the artwork settings. An odd picture never makes a silly card. */
    get ratio() {
      if (natural && prefs.artFit === "frame") return natural;
      if (natural && prefs.artFit === "adapt") return Math.min(1.6, Math.max(0.55, natural));
      return prefs.homeArtShape === "square" ? 1 : 3 / 4;
    },
    onload(e: Event) {
      const img = e.currentTarget as HTMLImageElement;
      if (img.naturalWidth && img.naturalHeight) shapes.set(id, (natural = img.naturalWidth / img.naturalHeight));
    },
    onerror() {
      if (!src) return;
      if (src === own && !retries) {
        fetched.delete(id);
        retries++;
      }
      broken = [...broken, src];
    },
  };
}
