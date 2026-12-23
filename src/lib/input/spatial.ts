// Which item lies up, down, left or right of another. Pure geometry on rectangles, so it is tested
// without a page (spatial.test.ts); input/focus.ts reads the page and applies the answer.
import type { Direction } from "./pads";

export interface Rect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface Item<T> {
  ref: T;
  rect: Rect;
  /** The part of the screen it belongs to (`data-nav-region`): moves stay in it while they can. */
  region: unknown;
  /** The boxes it scrolls in, innermost first: a list is walked to its end before leaving it. */
  scrollers?: unknown[];
  /** The header it sits in that stays put while the rest scrolls under it. */
  pinned?: unknown;
}

/** A part of the screen as one box. */
export interface Region {
  id: unknown;
  rect: Rect;
}

/** The left and right edge a run of Up and Down keeps to, so passing a short or wide row and coming
 * back lands on the item it started from. */
export type Column = Pick<Rect, "left" | "right">;

const width = (r: Rect) => r.right - r.left;
const height = (r: Rect) => r.bottom - r.top;

/** The space between `from` and `r` going `dir`, or null when `r` isn't that way. */
function gapTo(from: Rect, r: Rect, dir: Direction): number | null {
  const sideways = dir === "left" || dir === "right";
  // Neighbours may overlap a little: the focused card is drawn larger.
  const slack = Math.min(sideways ? Math.min(width(from), width(r)) : Math.min(height(from), height(r)), 40) * 0.3;
  const gap = dir === "right" ? r.left - from.right : dir === "left" ? from.left - r.right : dir === "down" ? r.top - from.bottom : from.top - r.bottom;
  if (gap < -slack) return null;
  // Its far edge must be past ours too: an item inside the current one isn't beside it.
  const past = dir === "right" ? r.right > from.right : dir === "left" ? r.left < from.left : dir === "down" ? r.bottom > from.bottom : r.top < from.top;
  return past ? Math.max(0, gap) : null;
}

const apart = (a: Column, b: Column) => Math.max(0, a.left - b.right, b.left - a.right);

/** How badly `r` fits the column: how far outside it, then how far its nearest edge is from the
 * column's, then left before right. */
const offColumn = (column: Column, r: Rect) =>
  apart(column, r) + Math.min(Math.abs(r.left - column.left), Math.abs(r.right - column.right)) * 0.1 + Math.abs(r.left - column.left) * 0.001;

function sideways<T>(from: Rect, items: Item<T>[], dir: Direction): Item<T> | null {
  let best: Item<T> | null = null;
  let bestScore = Infinity;
  for (const item of items) {
    const gap = gapTo(from, item.rect, dir);
    // Left and right stay in the row: the last card has nothing beside it, rather than the next row.
    if (gap === null || item.rect.top >= from.bottom || item.rect.bottom <= from.top) continue;
    const middle = Math.abs((item.rect.top + item.rect.bottom) / 2 - (from.top + from.bottom) / 2);
    const score = gap + middle * 0.3;
    if (score < bestScore) [best, bestScore] = [item, score];
  }
  return best;
}

/** The item of the nearest row going `dir` that fits the column best, and that row's items. */
function nearestRow<T>(from: Rect, items: Item<T>[], dir: Direction, column: Column): { best: Item<T>; row: Item<T>[] } | null {
  let nearest: Item<T> | null = null;
  let nearestGap = Infinity;
  for (const item of items) {
    const gap = gapTo(from, item.rect, dir);
    if (gap !== null && gap < nearestGap) [nearest, nearestGap] = [item, gap];
  }
  if (!nearest) return null;
  const line = nearest.rect;
  const row = items.filter((i) => gapTo(from, i.rect, dir) !== null && Math.min(i.rect.bottom, line.bottom) - Math.max(i.rect.top, line.top) >= Math.min(height(i.rect), height(line)) * 0.4);
  return { row, best: row.reduce((a, b) => (offColumn(column, b.rect) < offColumn(column, a.rect) ? b : a)) };
}

// Going down past a heading whose only button is at the far side, to the list under it.
const FAR = 240;
const HEADING = 90;

function vertically<T>(from: Rect, items: Item<T>[], dir: Direction, column: Column): Item<T> | null {
  // The nearest row first, so no row is ever out of reach.
  const near = nearestRow(from, items, dir, column);
  if (!near || dir === "up" || apart(column, near.best.rect) < FAR) return near?.best ?? null;
  const next = nearestRow(from, items.filter((i) => !near.row.includes(i)), dir, column);
  const under = next && apart(column, next.best.rect) === 0 && next.best.rect.top - near.best.rect.bottom < HEADING;
  // Going up stops at that button, so it can still be reached.
  return under ? next.best : near.best;
}

const within = <T>(from: Rect, items: Item<T>[], dir: Direction, column: Column) =>
  dir === "left" || dir === "right" ? sideways(from, items, dir) : vertically(from, items, dir, column);

/** The next item within the current part of the screen: first in the list it scrolls with, whose
 * hidden items may lie behind a header or a button next to it. */
export function nextItem<T>(from: Item<T>, items: Item<T>[], dir: Direction, column: Column = from.rect): Item<T> | null {
  const here = items.filter((i) => i.region === from.region && i.ref !== from.ref);
  const box = from.scrollers?.[0];
  const together = here.filter((i) => (!box || i.scrollers?.includes(box)) && (i.pinned ?? null) === (from.pinned ?? null));
  return within(from.rect, together, dir, column) ?? within(from.rect, here, dir, column);
}

/** The part of the screen to go to when this one has nothing more that way. Parts are big: one to
 * the side counts even when it is not level with the item (a button above a list beside it). */
export function nextRegion(from: Rect, regions: Region[], dir: Direction, column: Column = from): Region | null {
  const ahead: { region: Region; gap: number }[] = [];
  for (const region of regions) {
    const gap = gapTo(from, region.rect, dir);
    if (gap !== null) ahead.push({ region, gap });
  }
  const nearest = Math.min(...ahead.map((a) => a.gap));
  // Two side by side (the tabs and the tools): the one over our column.
  const off = (a: { region: Region }) => (dir === "left" || dir === "right" ? 0 : apart(column, a.region.rect));
  return ahead.filter((a) => a.gap <= nearest + 40).sort((a, b) => off(a) - off(b) || a.gap - b.gap)[0]?.region ?? null;
}

/** The item to land on when entering a part of the screen from outside it. */
export function entryItem<T>(from: Rect, items: Item<T>[], dir: Direction, column: Column = from): Item<T> | null {
  if (!items.length) return null;
  const direct = within(from, items, dir, column);
  if (direct) return direct;
  const middle = (r: Rect) => [(r.left + r.right) / 2, (r.top + r.bottom) / 2];
  const [x, y] = middle(from);
  const far = (i: Item<T>) => { const [ix, iy] = middle(i.rect); return Math.hypot(ix - x, iy - y); };
  return items.reduce((a, b) => (far(b) < far(a) ? b : a));
}
