// The one transition between a list and an opened item's info, for games and for ports and
// emulators alike: the list fades out and comes back as the rail beside the info (and back), and
// the rail is as wide as the card that was opened. Shell (games) and catalog (ports, emulators)
// both use it. Switching between items already in the rail needs no transition.
import { tick } from "svelte";
import { focusItem, focusSoon } from "$lib/input/focus";

/** Width of the rail's cards: the opened card's width in the list it came from. */
export const focusCard = $state({ width: 180 });

const CARD = "[data-home-card]";

/** Opens or closes an item's info with a fade. `id`, when opening from the list, measures that
 * card first so the rail matches it. `then` runs as soon as the change is on the page. */
export async function morphFocus(change: () => void, id?: string, then?: () => void): Promise<void> {
  if (id) {
    const w = document.querySelector<HTMLElement>(`${CARD}[data-game-id="${CSS.escape(id)}"]`)?.getBoundingClientRect().width;
    if (w) focusCard.width = w;
  }
  await fadeSwap(change, then);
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
