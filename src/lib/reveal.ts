// Long grids render a page at a time: this marks the end of what's shown and asks for more as
// the player scrolls near it, so a console with hundreds of ports opens at once.

/** Svelte action: calls `more` whenever the element comes within a screen of the viewport. */
export function revealMore(node: HTMLElement, more: () => void) {
  let cb = more;
  const io = new IntersectionObserver((entries) => entries.some((e) => e.isIntersecting) && cb(), { rootMargin: "800px 0px" });
  io.observe(node);
  return {
    update(next: () => void) {
      cb = next;
    },
    destroy: () => io.disconnect(),
  };
}

/** How many tiles a grid shows at first, and adds each time. */
export const PAGE = 60;
