<script lang="ts">
  // The header of an open list (a console folder in Library and Store, a game's ports): back,
  // the console's picture when there is one, name and a line.
  import ConsoleArt from "./ConsoleArt.svelte";
  import type { Game } from "$lib/api/api";
  import BackButton from "$lib/ui/BackButton.svelte";

  let {
    id,
    game,
    name,
    line,
    backLabel,
    onBack,
    class: extra = "",
  }: { id?: string; game?: Game; name: string; line: string; backLabel: string; onBack: () => void; class?: string } = $props();
</script>

<header class="folder-head {extra}">
  <BackButton label={backLabel} onclick={onBack} />
  {#if id}<span class="head-art"><ConsoleArt {id} {game} /></span>{/if}
  <div>
    <h2>{name}</h2>
    <p class="muted">{line}</p>
  </div>
</header>
