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

<AppRow item={catalogItem(o.id)} title={o.name} {lead}>
  {#snippet detail()}
    {kindLabel(o)}{#if o.recommended}{" · "}<em>{o.favourite ? "Your pick" : "Recommended"}</em>{/if}{#if installed}{" · Installed"}{/if}{#if ratingLine(o)}{" · "}{ratingLine(o)}{/if}
  {/snippet}
  {#snippet note()}
    {#if compatNote(compat)}<span class="save-compat" class:ok={compat === "works" || compat === "converts"} title={saveFile ?? undefined}>{compatNote(compat)}</span>{/if}
    {#if saveWarning(o)}<span class="save-warning" title={saveWarningDetail(o)}>{saveWarning(o)}</span>{/if}
  {/snippet}
  {@render children?.()}
</AppRow>
