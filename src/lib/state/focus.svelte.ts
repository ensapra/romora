// The one transition between a list and an opened item's info, for games and for ports and
// emulators alike: the list's cards glide into the rail beside the info (and back), and the rail
// is as wide as the card that was opened. Shell (games) and catalog (ports, emulators) both use it.
import { tick } from "svelte";
import { animateByKey, captureByKey } from "$lib/utils/focusMotion";

/** Width of the rail's cards: the opened card's width in the list it came from. */
export const focusCard = $state({ width: 180 });

const CARD = "[data-home-card]";

/** Runs `change` (open, switch or close) and animates every card from where it was. `id`, when
 * opening from the list, measures that card first so the rail matches it. */
export async function morphFocus(change: () => void, id?: string | null): Promise<void> {
  const before = captureByKey(CARD, "gameId");
  if (id) {
    const w = document.querySelector<HTMLElement>(`${CARD}[data-game-id="${CSS.escape(id)}"]`)?.getBoundingClientRect().width;
    if (w) focusCard.width = w;
  }
  change();
  await tick();
  await animateByKey(before, CARD, "gameId");
}

/** Fades the open info window out (pane, backdrop, wallpaper) before it goes: for leaving to
 * another screen, where the cards don't glide. */
export async function fadeOutInfo(duration = 180): Promise<void> {
  const parts = [...document.querySelectorAll<HTMLElement>(".info-pane, .info-scrim, .info-wall")];
  if (!parts.length || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  await Promise.all(parts.map((el) => el.animate([{ opacity: 1 }, { opacity: 0 }], { duration, fill: "forwards" }).finished.catch(() => {})));
}
