<script lang="ts">
  // One way to play (a port or an emulator) as a row, the same in the game's Ways to play
  // and in the download picker: picture, name, kind, Recommended / Your pick, score, save warning.
  import type { Snippet } from "svelte";
  import type { PlayOption } from "./api";
  import AppRow from "./AppRow.svelte";
  import { catalogItem } from "./catalog.svelte";
  import { ratingLine } from "./playOptions";
  import { kindLabel } from "./ports";
  import { saveWarning, saveWarningDetail } from "./saves";

  let {
    option: o,
    installed = false,
    lead,
    children,
  }: { option: PlayOption; installed?: boolean; lead?: Snippet; children?: Snippet } = $props();
</script>

<AppRow item={catalogItem(o.id)} title={o.name} {lead}>
  {#snippet detail()}
    {kindLabel(o)}{#if o.recommended}{" · "}<em>{o.favourite ? "Your pick" : "Recommended"}</em>{/if}{#if installed}{" · Installed"}{/if}{#if ratingLine(o)}{" · "}{ratingLine(o)}{/if}
  {/snippet}
  {#snippet note()}
    {#if saveWarning(o)}<span class="save-warning" title={saveWarningDetail(o)}>{saveWarning(o)}</span>{/if}
  {/snippet}
  {@render children?.()}
</AppRow>
