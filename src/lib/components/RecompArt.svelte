<script lang="ts" module>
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
  // Tile art for a game's ports: a colour field with the game's name and a "Port" tag, so it
  // never reads as the ROM. On it goes the game's cover when the player's library has one,
  // else the port's own icon, else a code-bracket mark.
  let {
    title,
    platform,
    console: consoleName,
    label = "PC port",
    bare = false,
  }: { title: string; platform: string; console: string; label?: string; /** Picture only: the tile around it writes the name. */ bare?: boolean } = $props();
  const hue = $derived([...title].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 11));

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
  {#if label}<span class="ribbon">{label}</span>{/if}
  {#if art && !failed && art.kind === "logo"}
    <img class="logo" src={picture(art.src)} alt="" onerror={() => (failed = true)} />
  {:else if !art || failed}
    <svg class="mark" viewBox="0 0 24 24" aria-hidden="true"><path d="M8 6l-5 6 5 6M16 6l5 6-5 6M13.5 4l-3 16" /></svg>
  {/if}
  {#if !bare}
    <span class="title">{title}</span>
    <span class="from">PC port · from {consoleName}</span>
  {/if}
</div>

<style>
  .recomp-art {
    position: relative;
    /* Text sizes follow the tile, so small phone tiles never stack the label on the title. */
    container-type: size;
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    gap: 4px;
    padding: 12px;
    box-sizing: border-box;
    overflow: hidden;
    color: var(--media-white);
    background:
      repeating-linear-gradient(135deg, color-mix(in srgb, var(--media-white) 5%, transparent) 0 2px, transparent 2px 10px),
      linear-gradient(160deg, hsl(var(--h) 35% 30%), hsl(calc(var(--h) + 40) 40% 14%));
    border-radius: inherit;
  }
  /* The game's own box art fills the tile, darkened at the foot so the name stays readable. */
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
  .cover .title,
  .cover .from,
  .cover .ribbon {
    position: relative;
    z-index: 1;
  }
  .cover .ribbon {
    position: absolute;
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
  .ribbon {
    position: absolute;
    top: 12px;
    right: 12px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: clamp(0.56rem, 6cqi, 0.68rem);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    padding: 2px 8px;
  }
  .mark {
    position: absolute;
    top: 12px;
    left: 12px;
    width: 24px;
    height: 24px;
    fill: none;
    stroke: color-mix(in srgb, var(--media-white) 85%, transparent);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .title {
    font-weight: 700;
    font-size: clamp(0.72rem, 9cqi, 0.95rem);
    line-height: 1.2;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .from {
    font-size: clamp(0.6rem, 6.5cqi, 0.7rem);
    opacity: 0.75;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  @container (max-height: 110px) {
    .recomp-art {
      padding: 8px;
    }
    .ribbon {
      top: 8px;
      right: 8px;
    }
    .mark {
      top: 8px;
      left: 8px;
      width: 18px;
      height: 18px;
    }
    .from {
      display: none;
    }
    .logo {
      top: 10%;
      max-height: 34%;
    }
  }
</style>
