<script lang="ts" module>
  import { api } from "./api";

  /** One banner lookup per game for the whole session, shared by the hero, rows and cards. */
  const banners = new Map<string, Promise<string | null>>();
  export function bannerFor(platform: string, title: string): Promise<string | null> {
    const key = `${platform}|${title}`;
    if (!banners.has(key)) {
      const ask = api.portBanner(platform, title).catch(() => null);
      // Only a picture is kept: nothing yet (offline) is asked again next time.
      ask.then((b) => b || banners.delete(key));
      banners.set(key, ask);
    }
    return banners.get(key)!;
  }
</script>

<script lang="ts">
  // Wide art for a Store item. A port shows its game's title screen, found by the game's name,
  // else its tile art. An emulator shows the console it plays (or the console the player is in).
  import type { StoreItem } from "./api";
  import ConsoleArt from "./ConsoleArt.svelte";
  import RecompArt from "./RecompArt.svelte";
  import { consoleName } from "./consoles";

  let { item, console: inConsole, ribbon = true }: { item: StoreItem; console?: string; ribbon?: boolean } = $props();

  const game = $derived(item.games.find((g) => !inConsole || g.platform === inConsole) ?? item.games[0]);
  const system = $derived(inConsole && item.systems.includes(inConsole) ? inConsole : item.systems[0]);
  let src = $state<string | null>(null);
  let failed = $state(false);

  $effect(() => {
    src = null;
    failed = false;
    if (item.kind === "emulator" || !game) return;
    let live = true;
    bannerFor(game.platform, game.title).then((b) => live && (src = b));
    return () => (live = false);
  });
</script>

<div class="store-art">
  {#if item.kind === "emulator"}
    {#if system}<ConsoleArt id={system} fill />{/if}
    <span class="emu-name">{item.name}</span>
    {#if ribbon}<span class="ribbon emu">Emulator</span>{/if}
  {:else if src && !failed}
    <img class="back" {src} alt="" aria-hidden="true" />
    <img class="shot" {src} alt="" onerror={() => (failed = true)} />
    {#if ribbon}<span class="ribbon">Port</span>{/if}
  {:else if game}
    <RecompArt title={game.title} platform={game.platform} console={consoleName(game.platform)} label={ribbon ? "Port" : ""} />
  {/if}
</div>

<style>
  .store-art {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: inherit;
    background: var(--surface-2);
  }
  /* The title screen is small and 4:3: a blurred copy fills the frame, the sharp one sits on it. */
  .back {
    position: absolute;
    inset: -10%;
    width: 120%;
    height: 120%;
    object-fit: cover;
    filter: blur(18px) brightness(0.55) saturate(1.3);
  }
  .shot {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
    image-rendering: pixelated;
  }
  .emu-name {
    position: absolute;
    left: 12px;
    bottom: 10px;
    color: #fff;
    font-weight: 700;
    font-size: 0.95rem;
    text-shadow: 0 2px 8px rgba(0, 0, 0, 0.5);
  }
  .ribbon {
    position: absolute;
    top: 10px;
    right: 10px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 0.64rem;
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    padding: 2px 8px;
  }
  .ribbon.emu {
    background: rgba(255, 255, 255, 0.9);
    color: #101217;
  }
  /* RecompArt shows an empty ribbon when asked for none. */
  .store-art :global(.ribbon:empty) {
    display: none;
  }
</style>
