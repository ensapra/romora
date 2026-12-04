<script lang="ts">
  // Tile art for a game's recomps. Deliberately unlike a ROM's box art: a plain colour field with
  // the game's name, a "Port" tag and a code-bracket mark, so it never reads as the ROM.
  let { title, console: consoleName, label = "PC port" }: { title: string; console: string; label?: string } = $props();
  const hue = $derived([...title].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 11));
</script>

<div class="recomp-art" style="--h: {hue}">
  <span class="ribbon">{label}</span>
  <svg class="mark" viewBox="0 0 24 24" aria-hidden="true"><path d="M8 6l-5 6 5 6M16 6l5 6-5 6M13.5 4l-3 16" /></svg>
  <span class="title">{title}</span>
  <span class="from">PC port · from {consoleName}</span>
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
    color: #fff;
    background:
      repeating-linear-gradient(135deg, rgba(255, 255, 255, 0.05) 0 2px, transparent 2px 10px),
      linear-gradient(160deg, hsl(var(--h) 35% 30%), hsl(calc(var(--h) + 40) 40% 14%));
    border-radius: inherit;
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
    stroke: rgba(255, 255, 255, 0.85);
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
  }
</style>
