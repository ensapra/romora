<script lang="ts" module>
  /** Successful banners shared across views; failed attempts remain retryable. */
  const found = new Map<string, string>();
</script>

<script lang="ts">
  import { picture } from "$lib/api/api";
  // Art for a Store item. A port shows its game's title screen, found by the game's name; an
  // emulator shows its own app icon. Both are fetched when first shown and kept in Romora's cache folder; with
  // nothing found, a port keeps its drawn tile and an emulator a letter.
  import type { StoreItem } from "$lib/api/api";
  import RecompArt from "./RecompArt.svelte";
  import { bannerUrls, boxartUrls } from "$lib/state/coverUrls.svelte";
  import { appIcon, appIconFailed } from "$lib/state/appIcons.svelte";
  import { hueOf } from "$lib/utils/hue";

  let {
    item,
    console: inConsole,
    tall = false,
  }: {
    item: StoreItem;
    console?: string;
    /** A port's upright picture (its source's capsule, else the game's box art), for tiles. */
    tall?: boolean;
  } = $props();

  const game = $derived(item.games.find((g) => !inConsole || g.platform === inConsole) ?? item.games[0]);
  const key = $derived(game ? `${tall ? "tall" : "wide"}|${item.id}|${game.platform}|${game.title}` : "");
  const tries = $derived.by(() => {
    if (!game) return [];
    if (found.has(key)) return [found.get(key)!];
    // The port's own pictures first, when its source gives them; guessed ones after.
    const own = (list: (string | null | undefined)[]) => list.filter((u): u is string => !!u && /^https:\/\//.test(u));
    if (tall) return [...own([item.pictures?.cover, game.cover]), ...boxartUrls(game.platform, game.title), ...own([item.banner])];
    return [...own([item.banner]), ...bannerUrls(game.platform, game.title)];
  });
  /** How many of a list failed. Other addresses to try are another list, begun from its first. */
  let failed = $state.raw<{ of: string[]; count: number }>({ of: [], count: 0 });
  const attempt = $derived(failed.of === tries ? failed.count : 0);
  const banner = $derived(tries[attempt] ?? null);
  /** The address that loaded: its <img> stays when `tries` changes around it, and won't load again. */
  let shown = $state<string | null>(null);
  const loaded = $derived(!!banner && shown === banner);

  const icon = $derived(appIcon(item));
  const hue = $derived(hueOf(item.name));

  const missed = () => (failed = { of: tries, count: attempt + 1 });
</script>

{#if item.kind === "emulator"}
  <div class="store-art emu" style="--h: {hue}">
    {#if icon}
      {#key icon}<img class="icon" src={picture(icon)} alt="" loading="lazy" decoding="async" onerror={() => appIconFailed(icon)} />{/key}
    {:else}
      <span class="letter">{item.name.slice(0, 1)}</span>
    {/if}
  </div>
{:else}
  <div class="store-art">
    {#if game && !loaded}
      <RecompArt title={game.title} platform={game.platform} />
    {/if}
    {#if banner}
      {#key banner}
        {#if !tall}<img class="back" class:on={loaded} src={picture(banner)} alt="" aria-hidden="true" loading="lazy" />{/if}
        <img
          class="shot"
          class:on={loaded}
          class:fill={tall}
          src={picture(banner)}
          alt=""
          loading="lazy"
          decoding="async"
          onload={() => {
            shown = banner;
            found.set(key, banner);
          }}
          onerror={missed}
        />
      {/key}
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
    border-radius: var(--radius-dialog);
    background: linear-gradient(150deg, hsl(var(--h) 30% 30%), hsl(calc(var(--h) + 40) 35% 16%));
    font-size: 2.4rem;
    font-weight: 800;
    color: color-mix(in srgb, var(--media-white) 90%, transparent);
  }
</style>
