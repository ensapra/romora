<script lang="ts">
  // The console bar above the Library's per-console sections. It sticks under the title bar;
  // a chip glides the page to its console, and while scrolling the chip of the section in view
  // lights up and slides into the middle of the bar.
  import ScrollRow from "./ScrollRow.svelte";

  let {
    consoles,
    sectionId,
    label = "Consoles",
  }: {
    /** What the chips are, for screen readers: "Consoles", "Letters"… */
    label?: string;
    consoles: { slug: string; name: string; count: number }[];
    /** The element id of a console's section. */
    sectionId: (slug: string) => string;
  } = $props();

  let bar = $state<HTMLElement>();
  let active = $state<string | null>(null);
  let stuck = $state(false);
  /** While a chip's jump is under way, scrolling doesn't change the lit chip. */
  let jumping = false;
  let jumpTimer: ReturnType<typeof setTimeout> | undefined;

  const titlebar = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--titlebar")) || 0;

  /** Slide the lit chip to the middle of the bar, without touching the page's own scroll. */
  function centre(slug: string | null) {
    const chip = bar?.querySelector<HTMLElement>(`[data-console="${slug}"]`);
    const row = chip?.parentElement;
    if (!chip || !row) return;
    const c = chip.getBoundingClientRect();
    const r = row.getBoundingClientRect();
    row.scrollTo({ left: row.scrollLeft + c.left - r.left - (r.width - c.width) / 2, behavior: "smooth" });
  }

  function light(slug: string | null) {
    if (slug === active) return;
    active = slug;
    centre(slug);
  }

  function spy() {
    if (!bar) return;
    const top = bar.getBoundingClientRect();
    stuck = window.scrollY > 0 && top.top <= titlebar() + 0.5;
    if (jumping) return;
    const line = top.bottom + 12;
    let current: string | null = null;
    for (const c of consoles) {
      const s = document.getElementById(sectionId(c.slug));
      if (s && s.getBoundingClientRect().top <= line) current = c.slug;
    }
    // At the very bottom the last section wins, even when it is short.
    if (current && window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 2) {
      current = consoles[consoles.length - 1].slug;
    }
    light(current);
  }

  function endJump() {
    clearTimeout(jumpTimer);
    jumpTimer = setTimeout(() => {
      jumping = false;
      spy();
    }, 60);
  }

  function jump(slug: string) {
    light(slug);
    jumping = true;
    clearTimeout(jumpTimer);
    // Not every webview fires scrollend; give up waiting after a while.
    jumpTimer = setTimeout(endJump, 1500);
    document.getElementById(sectionId(slug))?.scrollIntoView({ behavior: "smooth", block: "start" });
  }

  function toTop() {
    window.scrollTo({ top: 0, behavior: "smooth" });
  }

  $effect(() => {
    void consoles;
    spy();
    const onEnd = () => jumping && endJump();
    window.addEventListener("scroll", spy, { passive: true });
    window.addEventListener("scrollend", onEnd);
    window.addEventListener("resize", spy);
    return () => {
      window.removeEventListener("scroll", spy);
      window.removeEventListener("scrollend", onEnd);
      window.removeEventListener("resize", spy);
      clearTimeout(jumpTimer);
    };
  });
</script>

<div class="bar" class:stuck bind:this={bar}>
  <ScrollRow {label} class="chips-row">
    {#each consoles as c (c.slug)}
      <button class="chip" class:on={active === c.slug} data-console={c.slug} onclick={() => jump(c.slug)}>
        {c.name}<span class="n">{c.count}</span>
      </button>
    {/each}
  </ScrollRow>
  <button class="top" aria-label="Back to top" title="Back to top" onclick={toTop}>
    <svg viewBox="0 0 16 16"><path d="M8 13V3M3.5 7.5 8 3l4.5 4.5" /></svg>
  </button>
</div>

<style>
  .bar {
    position: sticky;
    top: var(--titlebar, 0px);
    z-index: 20;
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0 -28px 18px;
    padding: 10px 28px 4px;
    transition:
      background 0.2s,
      box-shadow 0.2s;
  }
  .bar.stuck {
    background: color-mix(in srgb, var(--bg) 94%, transparent);
    backdrop-filter: blur(14px);
    box-shadow: 0 1px 0 var(--line);
  }
  .bar :global(.chips-row) {
    flex: 1;
  }
  .chip {
    border: 0;
    border-radius: 999px;
    padding: 7px 14px;
    background: var(--surface);
    color: var(--muted);
    white-space: nowrap;
    font-size: 0.88rem;
    font-weight: 500;
    transition:
      background 0.2s,
      color 0.2s;
  }
  .chip:hover {
    color: var(--text);
  }
  .chip.on {
    background: var(--text);
    color: var(--bg);
  }
  .n {
    margin-left: 6px;
    opacity: 0.55;
    font-size: 0.8em;
  }
  .top {
    flex: none;
    width: 34px;
    height: 34px;
    margin-bottom: 6px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--surface);
    color: var(--text);
    display: grid;
    place-items: center;
    opacity: 0;
    visibility: hidden;
    transform: translateY(-4px) scale(0.9);
    transition:
      opacity 0.2s,
      transform 0.2s,
      visibility 0.2s,
      background 0.15s;
  }
  .stuck .top {
    opacity: 1;
    visibility: visible;
    transform: none;
  }
  .top:hover {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .top svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  @media (max-width: 600px) {
    .bar {
      margin-inline: -14px;
      padding-inline: 14px;
    }
  }
</style>
