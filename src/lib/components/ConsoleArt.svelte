<script lang="ts">
  import { picture, type Game } from "$lib/api/api";
  // The console's picture (RomM's icons, linked, not shipped) on a dark tile lit in the console's
  // colour. Romora's own drawn device shape shows instead when there's no picture or it can't load
  // (offline). With a `game`, its wide art lies behind, in that same colour.
  import { consoleIcon } from "$lib/utils/consoles";
  import { hueOf } from "$lib/utils/hue";
  import { wallpaperUrls } from "$lib/state/wallpapers.svelte";
  import { tileArt } from "$lib/utils/tileArt";
  let { id, game }: { id: string; game?: Game } = $props();
  const icon = $derived(consoleIcon(id));
  let failed = $state(false);
  let loaded = $state(false);

  type Shape = "pad" | "portrait" | "landscape" | "dual" | "disc" | "pc" | "phone";
  const shapes: Record<string, Shape> = {
    win: "pc", dos: "pc", linux: "pc", mac: "pc", browser: "pc",
    mobile: "phone", android: "phone", ios: "phone",
    gb: "portrait", gbc: "portrait",
    gba: "landscape", psp: "landscape", psvita: "landscape", ngp: "landscape", ws: "landscape",
    nds: "dual", "3ds": "dual",
    psx: "disc", ps2: "disc", dc: "disc",
  };
  const hues: Record<string, number> = {
    nes: 0, snes: 265, n64: 140, gb: 90, gbc: 300, gba: 250, nds: 210, "3ds": 355, wiiu: 195,
    psx: 220, ps2: 230, ps3: 240, ps4: 215, psp: 200, psvita: 205,
    xbox: 120, xbox360: 100, sms: 10, genesis: 20, dc: 25, pce: 35, ngp: 45, ws: 55,
  };
  const shape = $derived(shapes[id] ?? "pad");
  const hue = $derived(hues[id] ?? hueOf(id));

  const wide = $derived(game ? wallpaperUrls({ console: game.platform, title: game.name, igdb: game.igdb }) : []);
  let canvas = $state<HTMLCanvasElement>();
  let drawn = $state(false);
  $effect(() => {
    const to = canvas;
    if (!to) return;
    if (!wide.length) { drawn = false; return; }
    return tileArt(wide, (art) => {
      drawn = !!art;
      if (!art) return;
      to.width = art.width;
      to.height = art.height;
      to.getContext("2d")?.drawImage(art, 0, 0);
    }, picture);
  });
</script>

<span class="ground" class:drawn aria-hidden="true" style="--h: {hue}">
  {#if game}<canvas bind:this={canvas}></canvas>{/if}
</span>
<svg class="art" viewBox="0 0 120 90" aria-hidden="true">
  {#if !icon || failed}
  <g fill="none" stroke="rgba(255,255,255,0.92)" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">
    {#if shape === "pad"}
      <path d="M38 34h44c9 0 14 8 15 18l2 10c1 7-6 11-11 6l-7-7H39l-7 7c-5 5-12 1-11-6l2-10c1-10 6-18 15-18z" />
      <path d="M41 45v10M36 50h10" />
      <circle cx="78" cy="46" r="2.5" fill="rgba(255,255,255,0.92)" />
      <circle cx="85" cy="53" r="2.5" fill="rgba(255,255,255,0.92)" />
    {:else if shape === "portrait"}
      <rect x="44" y="14" width="32" height="62" rx="5" />
      <rect x="50" y="21" width="20" height="18" rx="2" />
      <path d="M52 55v8M48 59h8" />
      <circle cx="68" cy="57" r="2.2" fill="rgba(255,255,255,0.92)" />
      <circle cx="72" cy="62" r="2.2" fill="rgba(255,255,255,0.92)" />
    {:else if shape === "landscape"}
      <rect x="18" y="28" width="84" height="38" rx="12" />
      <rect x="42" y="34" width="36" height="26" rx="2" />
      <path d="M29 42v10M24 47h10" />
      <circle cx="89" cy="44" r="2.2" fill="rgba(255,255,255,0.92)" />
      <circle cx="94" cy="50" r="2.2" fill="rgba(255,255,255,0.92)" />
    {:else if shape === "pc"}
      <rect x="26" y="16" width="68" height="44" rx="4" />
      <path d="M52 60l-4 12h24l-4-12M42 74h36" />
    {:else if shape === "phone"}
      <rect x="44" y="12" width="32" height="66" rx="6" />
      <path d="M55 70h10" />
    {:else if shape === "dual"}
      <rect x="36" y="12" width="48" height="32" rx="4" />
      <rect x="44" y="18" width="32" height="20" rx="1.5" />
      <rect x="36" y="46" width="48" height="32" rx="4" />
      <rect x="48" y="51" width="24" height="18" rx="1.5" />
      <path d="M41 58v6M38 61h6" />
    {:else}
      <circle cx="60" cy="45" r="26" />
      <circle cx="60" cy="45" r="6" />
      <path d="M44 33a20 20 0 0 1 10-7" />
    {/if}
  </g>
  {/if}
</svg>
{#if icon && !failed}
  <img
    class="pic"
    class:loaded
    src={picture(icon)}
    alt=""
    loading="lazy"
    referrerpolicy="no-referrer"
    onload={() => (loaded = true)}
    onerror={() => (failed = true)}
  />
{/if}

<style>
  /* Dark in both themes, so the console stands out and the pages stay calm. */
  .ground {
    position: absolute;
    inset: 0;
    isolation: isolate;
    overflow: hidden;
    border-radius: inherit;
    background: hsl(var(--h) 18% 10%);
  }
  .ground canvas {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
    /* Bright art and dark art come out alike: grey, with less between them, then darker. */
    filter: grayscale(1) contrast(0.85) brightness(0.3);
    opacity: 0;
    transition: opacity 0.4s;
  }
  .drawn { --light: 0.24; }
  .drawn canvas { opacity: 1; }
  /* The console's colour over the art. */
  .ground::before {
    content: "";
    position: absolute;
    inset: 0;
    z-index: 1;
    background: hsl(var(--h) 42% 45%);
    mix-blend-mode: color;
    opacity: 0;
    transition: opacity 0.4s;
  }
  .drawn::before { opacity: 1; }
  /* A light in it behind the console, which a black one needs to be seen. */
  .ground::after {
    content: "";
    position: absolute;
    inset: 0;
    z-index: 2;
    border-radius: inherit;
    background: radial-gradient(65% 70% at 50% 55%, hsl(var(--h) 55% 58% / var(--light, 0.36)), transparent 100%);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--media-white) 7%, transparent);
  }
  .art {
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
  }
  .pic {
    position: absolute;
    inset: 8% 14%;
    width: 72%;
    height: 84%;
    object-fit: contain;
    filter: drop-shadow(0 6px 14px color-mix(in srgb, var(--media-black) 35%, transparent));
    opacity: 0;
    transform: translateY(4px) scale(0.98);
    transition: opacity 0.3s, transform 0.3s;
  }
  .pic.loaded {
    opacity: 1;
    transform: none;
  }
</style>
