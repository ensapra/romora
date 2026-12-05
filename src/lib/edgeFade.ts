/**
 * Marks which ends of a scroll area have more content beyond them, so CSS can fade the cut-off
 * items instead of showing a scrollbar. Sets `data-more-above` / `data-more-below` on the node.
 */
export function edgeFade(node: HTMLElement) {
  const update = () => {
    const above = node.scrollTop > 2;
    const below = node.scrollTop + node.clientHeight < node.scrollHeight - 2;
    node.toggleAttribute("data-more-above", above);
    node.toggleAttribute("data-more-below", below);
    // The same for a sideways strip (narrow screens).
    node.toggleAttribute("data-more-left", node.scrollLeft > 2);
    node.toggleAttribute("data-more-right", node.scrollLeft + node.clientWidth < node.scrollWidth - 2);
  };
  const ro = new ResizeObserver(update);
  ro.observe(node);
  for (const child of node.children) ro.observe(child);
  const mo = new MutationObserver(() => {
    for (const child of node.children) ro.observe(child);
    update();
  });
  mo.observe(node, { childList: true });
  node.addEventListener("scroll", update, { passive: true });
  update();
  return {
    destroy() {
      ro.disconnect();
      mo.disconnect();
      node.removeEventListener("scroll", update);
    },
  };
}
