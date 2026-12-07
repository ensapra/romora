<script lang="ts">
  // One way to play (a port or an emulator) as a row, the same in the game's Ways to play
  // and in the download picker: picture, name, kind, Recommended / Your pick, score, save warning.
  import type { Snippet } from "svelte";
  import type { PlayOption, SaveCompat } from "$lib/api/api";
  import AppRow from "./AppRow.svelte";
  import { catalogItem } from "$lib/state/catalog.svelte";
  import { ratingLine } from "$lib/utils/playOptions";
  import { kindLabel } from "$lib/utils/ports";
  import { compatNote, saveWarning, saveWarningDetail } from "$lib/utils/saves";

  let {
    option: o,
    installed = false,
    compat = null,
    saveFile = null,
    lead,
    children,
  }: {
    option: PlayOption;
    installed?: boolean;
    /** Whether the game's current save (`saveFile`) works with this way to play. */
    compat?: SaveCompat | null;
    saveFile?: string | null;
    lead?: Snippet;
    children?: Snippet;
  } = $props();
</script>

<!-- What happens to the save, as one plain icon; the full sentence shows on hover. -->
{#snippet saveTag(kind: string, tip: string)}
  <span class="save-tag {kind}" title={tip} aria-label={tip} role="img">
    <svg viewBox="0 0 24 24" aria-hidden="true">
      {#if kind === "works"}<path d="m4.5 12.5 5 5 10-11" />
      {:else if kind === "converts"}<path d="M19 9a7.5 7.5 0 0 0-13.4-2.2M5 15a7.5 7.5 0 0 0 13.4 2.2M5.5 3v4h4M18.5 21v-4h-4" />
      {:else if kind === "unknown"}<path d="M9 9a3 3 0 1 1 4.2 2.8c-.8.4-1.2 1-1.2 1.9M12 18v.01" />
      {:else if kind === "local"}<path d="M7 18h10a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.2 9.1 4.5 4.5 0 0 0 7 18zM4 4l16 16" />
      {:else}<path d="m6 6 12 12M18 6 6 18" />{/if}
    </svg>
  </span>
{/snippet}

<AppRow item={catalogItem(o.id)} title={o.name} {lead}>
  {#snippet detail()}
    {kindLabel(o)}{#if o.recommended}{" · "}<em>{o.favourite ? "Your pick" : "Recommended"}</em>{/if}{#if installed}{" · Installed"}{/if}{#if ratingLine(o)}{" · "}{ratingLine(o)}{/if}
  {/snippet}
  {@render children?.()}
  <!-- On the right, next to the row's star. -->
  {#if compatNote(compat) || saveWarning(o)}
    <span class="save-tags">
      {#if compatNote(compat)}{@render saveTag(compat!, `${compatNote(compat)}${saveFile ? ` (${saveFile})` : ""}`)}{/if}
      {#if saveWarning(o)}{@render saveTag("local", saveWarningDetail(o) ?? saveWarning(o)!)}{/if}
    </span>
  {/if}
</AppRow>

<style>
  .save-tags { margin-left: auto; display: flex; align-items: center; gap: 8px; flex: none; }
  .save-tag { display: grid; place-items: center; color: var(--c); cursor: help; }
  .save-tag svg { width: 20px; height: 20px; fill: none; stroke: currentColor; stroke-width: 2.6; stroke-linecap: round; stroke-linejoin: round; }
  .works { --c: var(--step-app); }
  .converts { --c: #b37cff; }
  .new { --c: var(--step-rom); }
  .unknown, .local { --c: var(--star); }
</style>
