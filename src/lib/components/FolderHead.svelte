<script lang="ts">
  // The header of an open list (a console folder in Library and Store, a game's ports): back,
  // the console's picture when there is one, name and a line.
  import ConsoleArt from "./ConsoleArt.svelte";

  let {
    id,
    name,
    line,
    backLabel,
    onBack,
    class: extra = "",
  }: { id?: string; name: string; line: string; backLabel: string; onBack: () => void; class?: string } = $props();
</script>

<header class="folder-head {extra}">
  <button class="btn ghost back" onclick={onBack} aria-label={backLabel}>
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
  </button>
  {#if id}<span class="head-art"><ConsoleArt {id} /></span>{/if}
  <div>
    <h2>{name}</h2>
    <p class="muted">{line}</p>
  </div>
</header>
