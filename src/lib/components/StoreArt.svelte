<script lang="ts" module>
  /** The banner that loaded for each game this session (null: none did), so later tiles skip the misses. */
  const found = new Map<string, string | null>();
</script>

<script lang="ts">
  // Art for a Store item. A port shows its game's title screen, found by the game's name; an
  // emulator shows its own app icon. Both are fetched when shown, never kept by Romora; with
  // nothing found, a port keeps its drawn tile and an emulator a letter.
  import type { StoreItem } from "$lib/api/api";
  import RecompArt from "./RecompArt.svelte";
  import { consoleName } from "$lib/utils/consoles";
  import { appIconUrl, bannerUrls, boxartUrls } from "$lib/utils/storeArt";
  import { deviceIcon } from "$lib/state/state.svelte";

  let {
    item,
    console: inConsole,
    ribbon = true,
    tall = false,
  }: {
    item: StoreItem;
    console?: string;
    ribbon?: boolean;
    /** A port's upright picture (its source's capsule, else the game's box art), for tiles. */
    tall?: boolean;
  } = $props();

  const game = $derived(item.games.find((g) => !inConsole || g.platform === inConsole) ?? item.games[0]);
  const key = $derived(game ? `${tall ? "tall" : "wide"}|${item.id}|${game.platform}|${game.title}` : "");
  const tries = $derived.by(() => {
    if (!game || found.get(key) === null) return [];
    if (found.has(key)) return [found.get(key)!];
    // The port's own pictures first, when its source gives them; guessed ones after.
    const own = (list: (string | null | undefined)[]) => list.filter((u): u is string => !!u && /^https:\/\//.test(u));
    if (tall) return [...own([item.pictures?.cover, game.cover]), ...boxartUrls(game.platform, game.title), ...own([item.banner])];
    return [...own([item.banner]), ...bannerUrls(game.platform, game.title)];
  });
  let attempt = $state(0);
  let loaded = $state(false);
  $effect(() => {
    void key;
    attempt = 0;
    loaded = false;
  });
  const banner = $derived(tries[attempt] ?? null);

  const icon = $derived(appIconUrl(item, deviceIcon(item.id)));
  let iconFailed = $state(false);
  $effect(() => {
    void icon;
    iconFailed = false;
  });
  const hue = $derived([...item.name].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 17));

  function missed() {
    if (attempt + 1 < tries.length) attempt++;
    else {
      found.set(key, null);
      attempt = tries.length;
    }
  }
</script>

{#if item.kind === "emulator"}
  <div class="store-art emu" style="--h: {hue}">
    {#if icon && !iconFailed}
      <img class="icon" src={icon} alt="" loading="lazy" decoding="async" onerror={() => (iconFailed = true)} />
    {:else}
      <span class="letter">{item.name.slice(0, 1)}</span>
    {/if}
    {#if ribbon}<span class="ribbon emu-ribbon">Emulator</span>{/if}
  </div>
{:else}
  <div class="store-art">
    {#if game && !loaded}
      <RecompArt title={game.title} platform={game.platform} console={consoleName(game.platform)} label={ribbon ? "Port" : ""} bare />
    {/if}
    {#if banner}
      {#key banner}
        {#if !tall}<img class="back" class:on={loaded} src={banner} alt="" aria-hidden="true" loading="lazy" />{/if}
        <img
          class="shot"
          class:on={loaded}
          class:fill={tall}
          src={banner}
          alt=""
          loading="lazy"
          decoding="async"
          onload={() => {
            loaded = true;
            found.set(key, banner);
          }}
          onerror={missed}
        />
      {/key}
      {#if ribbon && loaded}<span class="ribbon">Port</span>{/if}
    {/if}
  </div>
{/if}

<style>
  .store-art {
    position: relative;
    width: 100%;
    height: 100%;
    overflow: hidden;
    border-radius: inherit;
    background: var(--surface-2);
  }
  .store-art > :global(.recomp-art) {
    position: absolute;
    inset: 0;
  }
  /* The picture is small: a blurred copy fills the frame, the sharp one sits on it. */
  .back {
    position: absolute;
    inset: -12%;
    width: 124%;
    height: 124%;
    object-fit: cover;
    filter: blur(20px) brightness(0.5) saturate(1.3);
  }
  /* Whole picture, never cropped: the blurred copy fills what it doesn't. */
  /* --shot-left lets a layout keep the picture to one side (the Store banner, beside its text). */
  .shot {
    position: absolute;
    top: 0;
    left: var(--shot-left, 0%);
    width: calc(100% - var(--shot-left, 0%));
    height: 100%;
    object-fit: contain;
    image-rendering: pixelated;
  }
  /* Upright tiles: the picture fills the frame, cropped at the edges if it must. */
  .shot.fill {
    left: 0;
    width: 100%;
    object-fit: cover;
    image-rendering: auto;
  }
  .back,
  .shot {
    opacity: 0;
    transition: opacity 0.35s ease;
  }
  .back.on,
  .shot.on {
    opacity: 1;
  }
  /* An emulator is its icon alone, on whatever is behind it. */
  .emu {
    display: flex;
    align-items: center;
    justify-content: center;
    background: none;
  }
  .icon {
    width: 78%;
    height: 78%;
    object-fit: contain;
    filter: drop-shadow(0 6px 14px color-mix(in srgb, var(--media-black) 35%, transparent));
  }
  /* No icon: the first letter on a rounded square, the icon's size. */
  .letter {
    width: 70%;
    aspect-ratio: 1;
    display: grid;
    place-items: center;
    border-radius: 22%;
    background: linear-gradient(150deg, hsl(var(--h) 30% 30%), hsl(calc(var(--h) + 40) 35% 16%));
    font-size: 2.4rem;
    font-weight: 800;
    color: color-mix(in srgb, var(--media-white) 90%, transparent);
  }
  .ribbon {
    position: absolute;
    top: 10px;
    right: 10px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: var(--font-2xs);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    padding: 2px 8px;
  }
  .emu-ribbon {
    background: color-mix(in srgb, var(--media-white) 90%, transparent);
    color: #101217;
  }
  .store-art :global(.ribbon:empty) {
    display: none;
  }
</style>
