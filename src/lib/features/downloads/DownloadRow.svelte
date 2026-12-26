<script lang="ts">
  // One download: what it is, how far it is and what can be done about it.
  import type { DownloadJob } from "$lib/api/api";
  import AppThumb from "$lib/components/AppThumb.svelte";
  import { catalogItem } from "$lib/state/catalog.svelte";
  import { cancelDownload, pauseDownload, resumeDownload } from "$lib/state/downloads.svelte";
  import { gameCover } from "$lib/state/gameCovers.svelte";
  import { lib } from "$lib/state/state.svelte";
  import ConfirmButton from "$lib/ui/ConfirmButton.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import ProgressBar from "$lib/ui/ProgressBar.svelte";
  import { detail, gameIdOf, kindLine, outcome, progressOf } from "./jobs";

  let { job: j, flat = false }: { job: DownloadJob; /** Inside a card of its own. */ flat?: boolean } = $props();

  const ofGame = $derived(j.kind === "game" || j.kind === "save");
  const game = $derived(ofGame ? lib.games.find((g) => g.id === gameIdOf(j)) : undefined);
  /** The catalog entry of a port or emulator job ("app:<id>"), for its picture. */
  const item = $derived(ofGame ? undefined : catalogItem(j.id.replace(/^app:/, "")));
  const up = $derived(j.step === "upload");
</script>

<div class="row" class:flat class:done={j.status === "done"} class:waiting={j.status !== "running" && j.status !== "done"}>
  <span class="thumb">
    <AppThumb {item} cover={game ? gameCover(game) : null} name={j.title} />
    {#if j.kind === "save"}<span class="save" title={up ? "Save sent to RomM" : "Save brought from RomM"}><Icon name="save" size="13px" /></span>{/if}
  </span>
  <div class="body">
    <div class="head">
      <strong>{j.title}</strong>
      <span class="muted">{kindLine(j)}</span>
    </div>
    {#if j.status !== "done"}
      <!-- A save on its way to RomM fills the other way in its own colour, so up and down never look alike. -->
      <ProgressBar label="{j.title} progress" value={progressOf(j)} tone={j.status === "running" ? (up ? "up" : "accent") : "idle"} reverse={up} />
      <span class="detail" class:error={j.status === "failed"}>{detail(j)}</span>
    {/if}
  </div>
  {#if j.status === "done"}
    <span class="result"><span class="ok"><Icon name="check" size="14px" weight={2.6} />{outcome(j)}</span><span class="muted">{detail(j)}</span></span>
  {:else}
    <div class="buttons">
      {#if j.status === "failed"}
        <button class="btn compact-btn primary" onclick={() => resumeDownload(j.id)}>Retry</button>
      {:else if j.status === "paused"}
        <button class="btn compact-btn primary" onclick={() => resumeDownload(j.id)}>Resume</button>
      {:else if j.kind !== "save"}
        <button class="btn compact-btn" onclick={() => pauseDownload(j.id)} disabled={j.status === "running" && j.step !== "download"}>Pause</button>
      {/if}
      {#if j.kind === "save"}
        <!-- The save stays on this device either way, so this needs no second press. -->
        <button class="btn ghost compact-btn" onclick={() => cancelDownload(j.id)}>{j.status === "failed" ? "Dismiss" : "Cancel"}</button>
      {:else}
        <ConfirmButton label="Cancel" confirmLabel="Delete download?" onConfirm={() => cancelDownload(j.id)} />
      {/if}
    </div>
  {/if}
</div>

<style>
  .row { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 16px; min-width: 0; padding: 12px 16px; border-radius: var(--radius-card); background: var(--surface); }
  .flat { background: transparent; border-radius: 0; }
  .thumb { position: relative; display: flex; }
  /* Waiting in the queue: black and white until its turn. */
  .waiting :global(.app-thumb) { filter: grayscale(1); opacity: 0.75; }
  .save { position: absolute; right: -4px; bottom: -4px; width: 22px; height: 22px; border-radius: 50%; display: grid; place-items: center; background: var(--step-setup); color: var(--media-white); box-shadow: 0 0 0 2px var(--surface); }
  .body { display: flex; flex-direction: column; gap: 7px; min-width: 0; }
  .head { display: flex; align-items: baseline; gap: 10px; min-width: 0; }
  .head > *, .detail { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .head .muted, .detail { font-size: var(--font-caption); }
  .detail { color: var(--text-2); font-variant-numeric: tabular-nums; }
  .detail.error { color: var(--danger); }
  .done { --thumb-w: 40px; padding: 10px 16px; background: transparent; border-radius: 0; }
  .done .head { flex-direction: column; align-items: stretch; gap: 1px; }
  .result { display: flex; flex-direction: column; align-items: flex-end; gap: 1px; font-size: var(--font-caption); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .ok { display: inline-flex; align-items: center; gap: 5px; color: var(--text-2); font-weight: 600; }
  .ok > :global(.icon) { color: var(--accent); }
  .buttons { display: flex; gap: 6px; }
  @media (max-width: 600px) {
    .row { --thumb-w: 48px; grid-template-columns: auto minmax(0, 1fr); }
    .done { --thumb-w: 40px; grid-template-columns: auto minmax(0, 1fr) auto; gap: 12px; }
    .buttons { grid-column: 1 / -1; justify-content: flex-end; }
  }
</style>
