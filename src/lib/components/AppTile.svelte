<script lang="ts">
  // The one look for a port or an emulator anywhere in Romora (Store, Library, rows and grids).
  // A port: upright like a game's box, its own picture, its name over the game's name and a
  // "Port" badge, so it never passes for the game itself.
  // A stack of ports for one game is the same tile with the game's name and a count.
  // An emulator: its own app icon in a square outline, no backing, its name on a faded foot.
  // Lay tiles out in a `.tile-grid` (or `.tile-grid.square` for emulators) or a ScrollRow.
  import type { StoreItem } from "$lib/api/api";
  import { updateFor } from "$lib/state/appUpdates.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import StoreArt from "./StoreArt.svelte";

  let {
    railed = false,
    item,
    console: inConsole,
    sub = "",
    title,
    stack = 0,
    installed = false,
    onclick,
  }: {
    /** In the rail beside an opened item: its slot carries the card's place for the transition. */
    railed?: boolean;
    item: StoreItem;
    console?: string;
    /** Emulators: the line under the name. Ports always show their game's name there. */
    sub?: string;
    /** A stack of ports: the game's name, shown instead of the port's. */
    title?: string;
    /** How many ports the tile stands for, when more than one. */
    stack?: number;
    installed?: boolean;
    onclick?: () => void;
  } = $props();
  const port = $derived(item.kind !== "emulator");
  const games = $derived.by(() => {
    const own = item.games.filter((g) => !inConsole || g.platform === inConsole);
    const names = [...new Set((own.length ? own : item.games).map((g) => g.title))];
    return names.length > 1 ? `${names[0]} +${names.length - 1}` : (names[0] ?? "");
  });
  const name = $derived(title ?? item.name);
  const line = $derived(!port ? sub : stack > 1 ? `${stack} ways to play` : games);
  /** An installed one with a newer release out says so. A stack stands for several ports. */
  const update = $derived(stack > 1 ? undefined : updateFor(item.id));
  const badge = $derived(port ? (stack > 1 ? `${stack} ports` : "Port") : "");
</script>

<svelte:element
  this={onclick ? "button" : "div"}
  class="app-tile"
  class:square={!port}
  class:stacked={stack > 1}
  data-card
  data-item={item.id}
  data-hint={stack > 1 ? "Open" : railed ? "Show" : "Details"}
  data-home-card={railed ? undefined : ""}
  data-game-id={railed ? undefined : item.id}
  role={onclick ? undefined : "group"}
  aria-label={onclick ? undefined : name}
  {onclick}
>
  <span class="art"><StoreArt {item} console={inConsole} tall={port} /></span>
  {#if badge}
    <!-- Two overlapping squares (a copy, not the original) and what kind of port it is. -->
    <span class="badge" class:count={stack > 1} aria-label={badge} title={stack > 1 ? `${stack} ports of ${name}` : `${badge}: a native PC version, not the original game`}>
      <span class="mark"><Icon name="port" size="13px" /></span>
      {#if stack > 1}{stack}{/if}
    </span>
  {/if}
  <span class="details">
    <span class="name">{name}</span>
    {#if line}<span class="sub">{line}</span>{/if}
  </span>
  {#if update}<span class="tag" title="Version {update.latest} is out">Update</span>{:else if installed}<span class="tag here" title="Installed"><Icon name="check" size="13px" weight={2.6} /><span class="sr-only">Installed</span></span>{/if}
</svelte:element>

<style>
  .app-tile {
    --tile-h: 210px;
    position: relative;
    flex: none;
    display: block;
    width: calc(var(--tile-h) * 2 / 3);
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
  }
  button.app-tile:hover:not(:focus-visible) {
    border-color: var(--accent);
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
    background: var(--cover-foot);
    color: var(--media-white);
  }
  .name {
    font-weight: 600;
    line-height: 1.25;
  }
  .sub {
    font-size: var(--font-xs);
    color: var(--media-muted);
  }
  .name,
  .sub {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .badge {
    position: absolute;
    top: 8px;
    left: 8px;
    display: inline-flex;
    align-items: center;
    /* Just the mark, no word: minimal, but it never passes for the game itself. */
    justify-content: center;
    gap: 3px;
    border-radius: 999px;
    padding: 4px;
    background: color-mix(in srgb, var(--scrim) 78%, transparent);
    color: var(--media-white);
    font-size: var(--font-2xs);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    backdrop-filter: blur(4px);
  }
  .badge.count { padding: 3px 7px 3px 5px; }
  .badge .mark { color: var(--accent); }
  /* A stack: the tiles behind peek out at the top. */
  .stacked {
    overflow: visible;
  }
  /* The badge carries the port's symbol; the placeholder's own mark would sit under it. */
  .app-tile:not(.square) :global(.recomp-art .mark) {
    display: none;
  }
  .stacked::before,
  .stacked::after {
    content: "";
    position: absolute;
    left: 8%;
    right: 8%;
    top: -5px;
    height: 10px;
    border-radius: var(--radius) var(--radius) 0 0;
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-bottom: 0;
    z-index: -1;
  }
  .stacked::after {
    left: 16%;
    right: 16%;
    top: -9px;
    opacity: 0.6;
  }
  .stacked .art {
    border-radius: inherit;
    overflow: hidden;
  }
  .tag {
    position: absolute;
    top: 8px;
    right: 8px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: var(--font-2xs);
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    padding: 2px 7px;
  }
  /* Installed is the usual state, so it is a quiet check the size of the port's mark; the accent is
     left for an update. */
  .tag.here {
    padding: 4px;
    background: color-mix(in srgb, var(--scrim) 78%, transparent);
    color: var(--media-white);
    backdrop-filter: blur(4px);
  }

  /* Emulators: a square outline with the icon inside and the name on a faded foot, like a game
     card; nothing filled behind the icon. */
  .square {
    --tile-h: 132px;
    width: var(--tile-h);
    border: 1px solid var(--line);
    background: transparent;
  }
  .square .art {
    bottom: 22px;
  }
  .square .details {
    background: linear-gradient(to bottom, transparent, color-mix(in srgb, var(--scrim) 55%, transparent) 14px, color-mix(in srgb, var(--scrim) 80%, transparent));
  }
  button.square:hover:not(:focus-visible) {
    border-color: var(--accent);
  }
  .square .tag {
    top: 6px;
    right: 6px;
  }
  /* No artwork behind it here: the theme's own surface. */
  .square .tag.here {
    background: var(--surface-2);
    color: var(--text-2);
    backdrop-filter: none;
  }

  /* In a grid the tile takes the column's width. */
  :global(.tile-grid) > .app-tile {
    width: auto;
    height: auto;
    aspect-ratio: 2 / 3;
  }
  :global(.tile-grid) > .app-tile.square {
    aspect-ratio: 1;
  }
  @media (max-width: 600px) {
    .app-tile {
      --tile-h: 168px;
    }
    .app-tile.square {
      --tile-h: 112px;
    }
  }
</style>
