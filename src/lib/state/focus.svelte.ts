// The one transition between a list and an opened item's info, for games and for ports and
// emulators alike: the list's covers glide into the rail beside the info (and back), and the rail is
// as wide as the card that was opened, as long as the info keeps room for two columns (Shell.svelte).
// Shell (games) and catalog (ports, emulators) both use it. Switching between items already in the
// rail needs no transition.
import { tick } from "svelte";
import { focusItem, focusSoon } from "$lib/input/focus";

/** Width of the rail's cards: the opened card's width in the list it came from. */
export const focusCard = $state({ width: 180 });

const CARD = "[data-home-card]";

/** Opens or closes an item's info, its list's covers gliding to their new places. `id`, when opening
 * from the list, measures that card first so the rail matches it. `then` runs as soon as the change
 * is on the page. */
export async function morphFocus(change: () => void, id?: string, then?: () => void): Promise<void> {
  if (id) {
    const w = document.querySelector<HTMLElement>(`${CARD}[data-game-id="${CSS.escape(id)}"]`)?.getBoundingClientRect().width;
    if (w) focusCard.width = w;
  }
  await glide(change, then);
}

// The info comes in over the same time and curve (`--glide`, features/info/InfoPane.svelte).
const GLIDE = { duration: 260, easing: "cubic-bezier(.3,.7,.15,1)", fill: "both" } as const;

/** The pictures of the cards that can be seen now, and where: by item, on the page and in the rail.
 * `coming`: also those still loading, as all are in a list that was drawn this moment. */
function pictures(coming = false): Map<string, { img: HTMLImageElement; box: DOMRect }> {
  const seen = new Map<string, { img: HTMLImageElement; box: DOMRect }>();
  for (const card of document.querySelectorAll<HTMLElement>(`main ${CARD}[data-game-id]`)) {
    const all = [...card.querySelectorAll("img")];
    const loaded = all.find((i) => i.complete && i.naturalWidth && i.offsetWidth), img = loaded ?? (coming ? all[0] : undefined);
    if (!img || seen.has(card.dataset.gameId!)) continue;
    // A picture without a size yet will fill its card.
    const box = (img.offsetWidth ? img : (img.closest("[data-card]") ?? card)).getBoundingClientRect(), rail = card.closest(".home-focused .home-collection")?.getBoundingClientRect();
    const top = Math.max(0, rail?.top ?? 0), bottom = Math.min(innerHeight, rail?.bottom ?? innerHeight);
    if (box.bottom > top && box.top < bottom && box.right > 0 && box.left < innerWidth) seen.set(card.dataset.gameId!, { img, box });
  }
  return seen;
}

/** Runs `change`, and moves every cover that is seen before and after it from the one place to the
 * other. Copies move, over everything: the rail would cut off a cover on its way in. */
async function glide(change: () => void, then?: () => void): Promise<void> {
  const before = matchMedia("(prefers-reduced-motion: reduce)").matches ? null : pictures();
  if (!before?.size) return fadeSwap(change, then);
  const layer = document.createElement("div");
  layer.className = "gliding";
  layer.setAttribute("aria-hidden", "true");
  const copies = new Map([...before].map(([id, { img, box }]) => {
    const copy = new Image(), look = getComputedStyle(img);
    copy.src = img.currentSrc || img.src;
    copy.alt = "";
    Object.assign(copy.style, { left: `${box.left}px`, top: `${box.top}px`, width: `${box.width}px`, height: `${box.height}px`, objectFit: look.objectFit, filter: look.filter, opacity: look.opacity });
    layer.append(copy);
    return [id, copy];
  }));
  const done = (a: Animation) => a.finished.catch(() => {});
  document.body.append(layer);
  try {
    // An open info leaves first; the covers beside it wait in their places.
    const leaving = [...document.querySelectorAll(".info-pane, .info-scrim, .info-wall")].map((el) => el.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 90, fill: "forwards" }));
    await Promise.all(leaving.map(done));
    change();
    await tick();
    then?.();
    await tick(); // The rail has been put at the opened item (utils/focusMotion.ts).
    const after = pictures(true), view = document.querySelector("main .view");
    const real = view?.animate([{ opacity: 0 }, { opacity: 0, offset: 0.7 }, { opacity: 1 }], { ...GLIDE, easing: "linear" });
    const moves = [...copies].map(([id, copy]) => {
      const from = before.get(id)!.box, to = after.get(id)?.box;
      if (!to) return copy.animate([{ opacity: copy.style.opacity }, { opacity: 0 }], { duration: 120, fill: "both" });
      return copy.animate([{ transform: "none" }, { transform: `translate(${to.left - from.left}px, ${to.top - from.top}px) scale(${to.width / from.width}, ${to.height / from.height})` }], GLIDE);
    });
    await Promise.all([...moves, ...(real ? [real] : [])].map(done));
    real?.cancel();
    // The copies stay until what is under them is there too.
    await Promise.race([Promise.all([...after].map(([id, { img }]) => copies.has(id) && img.decode().catch(() => {}))), new Promise((r) => setTimeout(r, 300))]);
    await done(layer.animate([{ opacity: 1 }, { opacity: 0 }], { duration: 60, fill: "forwards" }));
  } finally {
    layer.remove();
  }
}

/** The card in the list of the item whose info just closed has focus again. */
export function focusCardOf(id: string | null | undefined) {
  if (id) focusItem(document.querySelector<HTMLElement>(`${CARD}[data-game-id="${CSS.escape(id)}"] [data-card], main [data-card][data-item="${CSS.escape(id)}"]`), { scroll: false });
}

/** From the open item's card in the rail into its info. */
export const focusPane = () => void focusSoon([".info-pane [data-primary]", ".info-pane *"]);

/** Opens the item before or after the open one in the rail beside its info. */
export function stepRail(by: 1 | -1) {
  const cards = [...document.querySelectorAll<HTMLElement>(`.home-collection ${CARD}`)];
  cards[cards.findIndex((c) => c.classList.contains("selected")) + by]?.querySelector<HTMLElement>("[data-card]")?.click();
}

const SCREEN = "main .view, .info-pane, .info-scrim, .info-wall";

/** Fades the whole screen (list and open info) out, runs `change`, and fades the result in: for
 * a hop to another screen, such as a port's "every port of this game" and Back from it. */
export async function fadeSwap(change: () => void, then?: () => void, duration = 160): Promise<void> {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) {
    change();
    await tick();
    return then?.();
  }
  const fade = (els: Element[], from: number, to: number) =>
    els.map((el) => el.animate([{ opacity: from }, { opacity: to }], { duration, easing: "ease", fill: "forwards" }));
  const outs = fade([...document.querySelectorAll(SCREEN)], 1, 0);
  await Promise.all(outs.map((a) => a.finished.catch(() => {})));
  change();
  await tick();
  then?.();
  const ins = fade([...document.querySelectorAll(SCREEN)], 0, 1);
  await Promise.all(ins.map((a) => a.finished.catch(() => {})));
  for (const a of [...outs, ...ins]) a.cancel();
}
