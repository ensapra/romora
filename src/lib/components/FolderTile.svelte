<script lang="ts">
  // A folder tile: the Store's consoles and ports, and the Library's consoles. Art, a name and one
  // line under it; grey while nothing in it is on this device. Lay tiles out in a `.folder-grid`.
  import type { Snippet } from "svelte";

  let {
    id,
    name,
    sub,
    off = false,
    onclick,
    art,
  }: { id: string; name: string; sub: string; off?: boolean; onclick: () => void; art: Snippet } = $props();
</script>

<button class="folder" class:off data-card data-hint="Open" data-id={id} {onclick}>
  <span class="art">{@render art()}</span>
  <span class="cname">{name}</span>
  <span class="muted sub">{sub}</span>
</button>

<style>
  .folder {
    border: 0;
    background: transparent;
    padding: 0;
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .art {
    position: relative;
    aspect-ratio: 4 / 3;
    border-radius: var(--radius);
    overflow: hidden;
    border: 2px solid transparent;
    transition: transform 0.15s, border-color 0.15s, filter 0.2s;
  }
  .folder:hover .art,
  .folder:focus-visible .art {
    transform: translateY(-2px);
  }
  .folder:hover:not(:focus-visible) .art {
    border-color: var(--accent);
  }
  .folder { border-radius: var(--radius); --focus-gap: 5px; }
  /* Same as a game that isn't downloaded: grey until something in it is on this device. */
  .folder.off .art {
    filter: grayscale(1) brightness(0.6);
  }
  .cname {
    font-weight: 600;
    margin-top: 4px;
  }
  .cname,
  .sub {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sub {
    font-size: var(--font-caption);
  }
</style>
