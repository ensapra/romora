// What lies over what. Everything that covers the app (a dialog, Settings, Search, a port's details
// over a game's) takes the next level as it opens, so the last one opened is both the one drawn on top
// and the one a controller, the keyboard and Back go to. Nothing picks a z-index of its own.
import { onDestroy } from "svelte";

/** Over everything on a page (the phone's tabs are at 25), under the title bar, hints and pop-ups. */
const LOWEST = 30;
const levels = new Set<number>();
const nodes = new Map<HTMLElement, number>();

/** The z-index of a layer being created, until it closes; its panel goes one above its scrim. */
export function openLevel(): number {
  const level = Math.max(LOWEST, ...[...levels].map((l) => l + 2));
  levels.add(level);
  onDestroy(() => levels.delete(level));
  return level;
}

export const enterLayer = (node: HTMLElement, level: number) => void nodes.set(node, level);
export const leaveLayer = (node: HTMLElement) => void nodes.delete(node);

/** The layer in front, or null when nothing covers the app. */
export function frontLayer(): HTMLElement | null {
  let front: HTMLElement | null = null;
  for (const [node, level] of nodes) if (!front || level > nodes.get(front)!) front = node;
  return front;
}
