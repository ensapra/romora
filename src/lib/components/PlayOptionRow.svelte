<script lang="ts">
  // One way to play (a port or an emulator) as a row, the same in the game's Ways to play
  // and in the download picker: picture, name, kind, Recommended / Your pick, score, and one status icon.
  import type { Snippet } from "svelte";
  import type { PlayOption, SaveCompat } from "$lib/api/api";
  import AppRow from "./AppRow.svelte";
  import { updateFor } from "$lib/state/appUpdates.svelte";
  import { catalogItem } from "$lib/state/catalog.svelte";
  import StatusIcon from "$lib/ui/StatusIcon.svelte";
  import { playStatus, ratingLine } from "$lib/utils/playOptions";
  import { kindLabel } from "$lib/utils/ports";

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

  const status = $derived(playStatus(o, compat, saveFile));
</script>

<AppRow item={catalogItem(o.id)} title={o.name} {lead}>
  {#snippet detail()}
    {kindLabel(o)}{#if o.recommended}{" · "}<em>{o.favourite ? "Your pick" : "Recommended"}</em>{/if}{#if installed}{" · Installed"}{#if updateFor(o.id)}{" · Update available"}{/if}{/if}{#if ratingLine(o)}{" · "}{ratingLine(o)}{/if}
  {/snippet}
  {@render children?.()}
  <!-- On the right, next to the row's star. One icon: a tick when it works fully here, else its main problem; it explains itself. -->
  <span class="status-slot"><StatusIcon kind={status.kind} lines={status.lines} /></span>
</AppRow>

<style>
  .status-slot { margin-left: auto; display: flex; align-items: center; flex: none; }
</style>
