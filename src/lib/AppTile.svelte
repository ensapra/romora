<script lang="ts">
  // The one look for a port or an emulator anywhere in Romora (Store, Library, rows and grids).
  // A port: its game's title screen, wide, with its name on a faded foot like a game card.
  // An emulator: its own app icon on a square, no backing, its name under it.
  // Lay tiles out in a `.tile-grid` (or `.tile-grid.square` for emulators) or a ScrollRow.
  import type { StoreItem } from "./api";
  import StoreArt from "./StoreArt.svelte";

  let {
    item,
    console: inConsole,
    sub = "",
    installed = false,
    onclick,
  }: { item: StoreItem; console?: string; sub?: string; installed?: boolean; onclick?: () => void } = $props();
  const port = $derived(item.kind !== "emulator");
</script>

<svelte:element
  this={onclick ? "button" : "div"}
  class="app-tile"
  class:square={!port}
  data-card
  data-item={item.id}
  role={onclick ? undefined : "group"}
  aria-label={onclick ? undefined : item.name}
  {onclick}
>
  <span class="art"><StoreArt {item} console={inConsole} ribbon={false} /></span>
  <span class="details">
    <span class="name">{item.name}</span>
    {#if sub}<span class="sub">{sub}</span>{/if}
  </span>
  {#if installed}<span class="tag">Installed</span>{/if}
</svelte:element>

<style>
  .app-tile {
    --tile-h: 132px;
    position: relative;
    flex: none;
    display: block;
    width: calc(var(--tile-h) * 16 / 9);
    height: var(--tile-h);
    border: 2px solid transparent;
    border-radius: var(--radius);
    padding: 0;
    overflow: hidden;
    background: var(--surface);
    color: inherit;
    font: inherit;
    text-align: left;
    transition: transform 0.15s, border-color 0.15s;
  }
  button.app-tile:hover,
  button.app-tile:focus-visible {
    transform: translateY(-2px);
    border-color: var(--accent);
    outline: none;
  }
  .art {
    position: absolute;
    inset: 0;
  }
  .details {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    display: flex;
    flex-direction: column;
    padding: 16px 10px 8px;
    background: linear-gradient(to bottom, rgba(10, 12, 17, 0), rgba(10, 12, 17, 0.7) 14px, rgba(10, 12, 17, 0.9) 100%);
    color: #fff;
  }
  .name {
    font-weight: 600;
    line-height: 1.25;
  }
  .sub {
    font-size: 0.75rem;
    color: #d3d7df;
  }
  .name,
  .sub {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .tag {
    position: absolute;
    top: 8px;
    right: 8px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 0.62rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    padding: 2px 7px;
  }

  /* Emulators: the icon alone, then its name; no card behind it. */
  .square {
    width: var(--tile-h);
    background: transparent;
    overflow: visible;
    display: flex;
    flex-direction: column;
    align-items: center;
  }
  /* The icon sits in a rounded outline, with nothing filled behind it. */
  .square .art {
    position: relative;
    inset: auto;
    flex: 1;
    width: 100%;
    min-height: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    overflow: hidden;
  }
  button.square:hover,
  button.square:focus-visible {
    border-color: transparent;
  }
  button.square:hover .art,
  button.square:focus-visible .art {
    border-color: var(--accent);
  }
  .square .details {
    position: static;
    width: 100%;
    align-items: center;
    padding: 4px 4px 2px;
    background: none;
    color: var(--text);
    text-align: center;
  }
  .square .sub {
    color: var(--muted);
  }
  .square .details > * {
    max-width: 100%;
  }
  .square .tag {
    top: 4px;
    right: 4px;
  }

  /* In a grid the tile takes the column's width. */
  :global(.tile-grid) > .app-tile {
    width: auto;
    height: auto;
    aspect-ratio: 16 / 9;
  }
  :global(.tile-grid) > .app-tile.square {
    aspect-ratio: auto;
  }
  :global(.tile-grid) > .app-tile.square .art {
    flex: none;
    aspect-ratio: 1;
  }
  @media (max-width: 600px) {
    .app-tile {
      --tile-h: 112px;
    }
  }
</style>
