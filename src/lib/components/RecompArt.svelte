<script lang="ts" module>
  import Icon from "$lib/ui/Icon.svelte";
  import { api, imageSrc, type PortArt, picture } from "$lib/api/api";

  /** One lookup per game for the whole session, shared by its tile and its sheet. */
  const found = new Map<string, Promise<PortArt | null>>();
  function artFor(platform: string, title: string): Promise<PortArt | null> {
    const key = `${platform}|${title}`;
    if (!found.has(key)) {
      const ask = api.portArt(platform, title).catch(() => null);
      // Only a picture is kept: nothing yet (offline, library still loading) is asked again later.
      ask.then((a) => a || found.delete(key));
      found.set(key, ask);
    }
    return found.get(key)!;
  }
</script>

<script lang="ts">
  import { hueOf } from "$lib/utils/hue";
  // Drawn art for a port with no picture of its own: a colour field with the game's cover when the
  // player's library has one, else the port's icon or logo, else a code-bracket mark. The tile
  // around it writes the names.
  let { title, platform }: { title: string; platform: string } = $props();
  const hue = $derived(hueOf(title));

  let el: HTMLElement;
  let art = $state<{ src: string; kind: PortArt["kind"] } | null>(null);
  let failed = $state(false);

  // Looked up once the tile is near the screen, like game covers.
  $effect(() => {
    const key = `${platform}|${title}`;
    art = null;
    failed = false;
    let live = true;
    const io = new IntersectionObserver(
      async ([entry]) => {
        if (!entry.isIntersecting) return;
        io.disconnect();
        const a = await artFor(platform, title);
        const src = imageSrc(a?.path ?? null);
        if (live && a && src && key === `${platform}|${title}`) art = { src, kind: a.kind };
      },
      { rootMargin: "300px" },
    );
    io.observe(el);
    return () => {
      live = false;
      io.disconnect();
    };
  });
</script>

<div class="recomp-art" class:cover={art?.kind === "cover" && !failed} style="--h: {hue}" bind:this={el}>
  {#if art && !failed && art.kind === "cover"}
    <img class="cover-img" src={picture(art.src)} alt="" onerror={() => (failed = true)} />
  {/if}
  {#if art && !failed && art.kind === "logo"}
    <img class="logo" src={picture(art.src)} alt="" onerror={() => (failed = true)} />
  {:else if !art || failed}
    <span class="mark"><Icon name="code" size="100%" /></span>
  {/if}
</div>

<style>
  .recomp-art {
    position: relative;
    container-type: size;
    width: 100%;
    height: 100%;
    overflow: hidden;
    background:
      repeating-linear-gradient(135deg, color-mix(in srgb, var(--media-white) 5%, transparent) 0 2px, transparent 2px 10px),
      linear-gradient(160deg, hsl(var(--h) 35% 30%), hsl(calc(var(--h) + 40) 40% 14%));
    border-radius: inherit;
  }
  /* The game's own box art fills the tile, darkened at the foot so a name over it stays readable. */
  .cover-img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .cover::after {
    content: "";
    position: absolute;
    inset: 0;
    background: linear-gradient(to top, color-mix(in srgb, var(--media-black) 80%, transparent), transparent 60%);
  }
  /* The port's own icon or logo, centred above the name. */
  .logo {
    position: absolute;
    top: 12%;
    left: 50%;
    transform: translateX(-50%);
    width: auto;
    height: auto;
    max-width: 60%;
    max-height: 38%;
    object-fit: contain;
    filter: drop-shadow(0 4px 12px color-mix(in srgb, var(--media-black) 45%, transparent));
  }
  .mark {
    position: absolute;
    top: 12px;
    left: 12px;
    width: 24px;
    height: 24px;
    color: color-mix(in srgb, var(--media-white) 85%, transparent);
  }
  @container (max-height: 110px) {
    .mark {
      top: 8px;
      left: 8px;
      width: 18px;
      height: 18px;
    }
    .logo {
      top: 10%;
      max-height: 34%;
    }
  }
</style>
