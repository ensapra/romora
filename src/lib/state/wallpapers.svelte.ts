// Wallpaper candidates are lazy, credential-free lookups. picture() uses the disk cache in Tauri.
import { SvelteMap } from "svelte/reactivity";
import { api, type WallpaperQuery } from "$lib/api/api";
import { art } from "./artwork.svelte";
import { UNANSWERED } from "./coverUrls.svelte";

const answers = new SvelteMap<string, string[]>();
const pending = new Set<string>();
let generation = $state(0);
export function wallpaperUrls(query: WallpaperQuery): string[] {
  const version = generation;
  const key = JSON.stringify([query, art.version]);
  const known = answers.get(key);
  if (known) return known;
  if (!pending.has(key)) {
    pending.add(key);
    api.addonWallpapers(query).then((urls) => {
      if (version === generation) answers.set(key, urls);
    }).catch(() => {}).finally(() => { if (version === generation) pending.delete(key); });
  }
  return UNANSWERED;
}
export function wallpapersChanged() { generation++; pending.clear(); answers.clear(); }
