type Position = { element: HTMLElement; rect: DOMRect };
const running = new WeakMap<HTMLElement, Animation>();
type ArtworkCopy = { element: HTMLElement; objectFit: string; objectPosition: string; radius: string };
export type ArtworkSnapshot = { source: HTMLElement; rect: DOMRect; copy: ArtworkCopy };
type ArtworkRun = { animation: Animation; proxy: HTMLElement; restore: () => void };
let artworkRun: ArtworkRun | null = null;

/** Capture a collection before its layout changes, then animate every item to its new position. */
export function captureLayout(root: ParentNode, selector: string): Position[] {
  return [...root.querySelectorAll<HTMLElement>(selector)].map((element) => ({ element, rect: element.getBoundingClientRect() }));
}

export async function animateLayout(items: Position[], duration = 380): Promise<void> {
  await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  for (const { element, rect } of items) {
    if (!element.isConnected) continue;
    running.get(element)?.cancel();
    running.delete(element);
    const next = element.getBoundingClientRect();
    const dx = rect.left - next.left;
    const dy = rect.top - next.top;
    const sx = next.width ? rect.width / next.width : 1;
    const sy = next.height ? rect.height / next.height : 1;
    if (Math.abs(dx) + Math.abs(dy) + Math.abs(sx - 1) + Math.abs(sy - 1) < 0.01) continue;
    const animation = element.animate(
      [
        { transformOrigin: "top left", transform: `translate(${dx}px, ${dy}px) scale(${sx}, ${sy})` },
        { transformOrigin: "top left", transform: "translate(0, 0) scale(1, 1)" },
      ],
      { duration, easing: "cubic-bezier(.22,.75,.2,1)" },
    );
    running.set(element, animation);
    void animation.finished.finally(() => { if (running.get(element) === animation) running.delete(element); }).catch(() => {});
  }
}

/** Clone an artwork element and capture its viewport rect before the surrounding UI changes. */
export function captureArtwork(source: HTMLElement | null): ArtworkSnapshot | null {
  if (!source?.isConnected) return null;
  const rect = source.getBoundingClientRect();
  if (!rect.width || !rect.height) return null;
  return { source, rect, copy: copyArtwork(source) };
}

function copyArtwork(source: HTMLElement): ArtworkCopy {
  const style = getComputedStyle(source);
  const element = source.cloneNode(true) as HTMLElement;
  const clean = (node: Element) => {
    node.removeAttribute("id");
    node.removeAttribute("tabindex");
    node.setAttribute("aria-hidden", "true");
    for (const child of node.children) clean(child);
  };
  clean(element);
  element.style.setProperty("width", "100%", "important");
  element.style.setProperty("height", "100%", "important");
  element.style.setProperty("opacity", "1", "important");
  element.style.setProperty("max-width", "none", "important");
  element.style.setProperty("max-height", "none", "important");
  element.style.setProperty("margin", "0", "important");
  if (element instanceof HTMLImageElement) {
    element.style.objectFit = style.objectFit;
    element.style.objectPosition = style.objectPosition;
  }
  return { element, objectFit: style.objectFit, objectPosition: style.objectPosition, radius: style.borderRadius };
}

/**
 * Animate a captured artwork copy from its old viewport position to a live target element.
 * Capture with `captureArtwork` before changing or removing the source; pass the snapshot after
 * the destination has mounted. A plain element is also accepted for same-layout transitions.
 */
export async function transitionArtwork(
  from: HTMLElement | ArtworkSnapshot | null,
  to: HTMLElement | null,
  options: { duration?: number; targetRect?: DOMRect } = {},
): Promise<void> {
  cancelArtworkTransition();
  if (!to?.isConnected || (typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches)) return;
  const snapshot = from instanceof HTMLElement ? captureArtwork(from) : from;
  if (!snapshot || snapshot.source === to) return;
  const targetRect = options.targetRect ?? to.getBoundingClientRect();
  const { rect } = snapshot;
  if (!targetRect.width || !targetRect.height) return;

  const proxy = document.createElement("div");
  proxy.setAttribute("aria-hidden", "true");
  proxy.inert = true;
  Object.assign(proxy.style, {
    position: "fixed",
    left: `${rect.left}px`,
    top: `${rect.top}px`,
    width: `${rect.width}px`,
    height: `${rect.height}px`,
    margin: "0",
    padding: "0",
    overflow: "hidden",
    borderRadius: snapshot.copy.radius,
    pointerEvents: "none",
    transformOrigin: "top left",
    zIndex: "10000",
    willChange: "transform",
  });
  proxy.append(snapshot.copy.element);
  document.body.append(proxy);

  const source = snapshot.source;
  const sourceOpacity = source.style.opacity;
  const targetOpacity = to.style.opacity;
  source.style.opacity = "0";
  to.style.opacity = "0";
  let restored = false;
  const restore = () => {
    if (restored) return;
    restored = true;
    if (source.isConnected) source.style.opacity = sourceOpacity;
    if (to.isConnected) to.style.opacity = targetOpacity;
  };

  const dx = targetRect.left - rect.left;
  const dy = targetRect.top - rect.top;
  const sx = targetRect.width / rect.width;
  const sy = targetRect.height / rect.height;
  const animation = proxy.animate(
    [
      { transform: "translate(0, 0) scale(1, 1)" },
      { transform: `translate(${dx}px, ${dy}px) scale(${sx}, ${sy})` },
    ],
    { duration: options.duration ?? 420, easing: "cubic-bezier(.22,.75,.2,1)", fill: "both" },
  );
  const run: ArtworkRun = { animation, proxy, restore };
  artworkRun = run;
  try {
    await animation.finished;
  } catch {
    // Cancellation is an expected way to interrupt an in-flight navigation transition.
  } finally {
    if (artworkRun === run) {
      artworkRun = null;
      proxy.remove();
      restore();
    }
  }
}

/** Stop the current shared-art animation and restore both real artwork elements. */
export function cancelArtworkTransition(): void {
  const run = artworkRun;
  if (!run) return;
  artworkRun = null;
  run.animation.cancel();
  run.proxy.remove();
  run.restore();
}

/** Scrolls the games rail so the selected game sits in its middle (across or down, whichever way
 * the rail scrolls), without moving the page around it. */
export function centerSelected(): void {
  scrollToSelected();
  // Again once the selected card has finished growing, so it ends exactly in the middle.
  setTimeout(scrollToSelected, 420);
}

function scrollToSelected(): void {
  const card = document.querySelector<HTMLElement>("[data-home-card].selected");
  const rail = card?.closest<HTMLElement>(".home-collection");
  if (!card || !rail) return;
  const c = card.getBoundingClientRect();
  const r = rail.getBoundingClientRect();
  const motion = matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth";
  rail.scrollTo({
    left: rail.scrollLeft + c.left - r.left - (r.width - c.width) / 2,
    top: rail.scrollTop + c.top - r.top - (r.height - c.height) / 2,
    behavior: motion,
  });
}

/** Like captureLayout, but by key: the same item can be a different element after the change
 * (a Store tile moving into the rail beside a port's details). */
export function captureByKey(selector: string, key: string): Map<string, DOMRect> {
  const out = new Map<string, DOMRect>();
  for (const el of document.querySelectorAll<HTMLElement>(selector)) {
    const k = el.dataset[key];
    if (k && !out.has(k)) out.set(k, el.getBoundingClientRect());
  }
  return out;
}

/** Animates every item matching `selector` from where its key was before, like animateLayout. */
export async function animateByKey(before: Map<string, DOMRect>, selector: string, key: string, duration = 380): Promise<void> {
  const items: Position[] = [];
  for (const element of document.querySelectorAll<HTMLElement>(selector)) {
    const rect = before.get(element.dataset[key] ?? "");
    if (rect) items.push({ element, rect });
  }
  await animateLayout(items, duration);
}
