/** Scrolls the games rail so the selected game sits in its middle (across or down, whichever way
 * the rail scrolls), without moving the page around it. A rail that is only just `opening` is there
 * at once; it glides only from one game to the next. */
export function centerSelected(opening = false): void {
  scrollToSelected(opening);
  // Again once the selected card has finished growing, so it ends exactly in the middle.
  setTimeout(() => scrollToSelected(opening), 420);
}

function scrollToSelected(atOnce: boolean): void {
  const card = document.querySelector<HTMLElement>("[data-home-card].selected");
  const rail = card?.closest<HTMLElement>(".home-collection");
  if (!card || !rail) return;
  const c = card.getBoundingClientRect();
  const r = rail.getBoundingClientRect();
  const motion = atOnce || matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth";
  rail.scrollTo({
    left: rail.scrollLeft + c.left - r.left - (r.width - c.width) / 2,
    top: rail.scrollTop + c.top - r.top - (r.height - c.height) / 2,
    behavior: motion,
  });
}
