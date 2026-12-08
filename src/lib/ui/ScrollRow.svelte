<script lang="ts">
  // A row that scrolls sideways: mouse wheel (vertical wheel too), drag, touch, arrow buttons at the edges, and the
  // focused item (keyboard or controller) always scrolled into view.
  import type { Snippet } from "svelte";

  let { children, label, class: className = "" }: { children: Snippet; label: string; class?: string } = $props();

  let el = $state<HTMLElement>();
  let atStart = $state(true);
  let atEnd = $state(true);

  function update() {
    if (!el) return;
    atStart = el.scrollLeft <= 1;
    atEnd = el.scrollLeft + el.clientWidth >= el.scrollWidth - 1;
  }

  $effect(() => {
    if (!el) return;
    const row = el;
    const ro = new ResizeObserver(update);
    // Items often arrive after the row (the Store's list loads later): watch those too.
    const watch = () => {
      ro.disconnect();
      ro.observe(row);
      for (const c of row.children) ro.observe(c);
      update();
    };
    const mo = new MutationObserver(watch);
    mo.observe(row, { childList: true });
    watch();
    return () => {
      mo.disconnect();
      ro.disconnect();
    };
  });

  // Over a row the wheel scrolls it sideways, never the page. Svelte's onwheel is passive (it
  // can't stop the page scrolling), so listen directly.
  $effect(() => {
    if (!el) return;
    const row = el;
    const wheel = (e: WheelEvent) => {
      if (row.scrollWidth <= row.clientWidth || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
      e.preventDefault();
      const px = e.deltaMode === 1 ? e.deltaY * 40 : e.deltaMode === 2 ? e.deltaY * row.clientWidth : e.deltaY;
      row.scrollBy({ left: px, behavior: "auto" });
    };
    row.addEventListener("wheel", wheel, { passive: false });
    return () => row.removeEventListener("wheel", wheel);
  });

  // Drag with the mouse; a drag doesn't count as a click on the chip under it.
  let drag: { x: number; left: number; moved: boolean } | null = null;
  function down(e: PointerEvent) {
    if (e.pointerType !== "mouse" || !el) return;
    drag = { x: e.clientX, left: el.scrollLeft, moved: false };
  }
  function move(e: PointerEvent) {
    if (!drag || !el) return;
    const dx = e.clientX - drag.x;
    if (Math.abs(dx) > 4) drag.moved = true;
    if (drag.moved) el.scrollLeft = drag.left - dx;
  }
  function up() {
    setTimeout(() => (drag = null));
  }
  function click(e: MouseEvent) {
    if (drag?.moved) {
      e.stopPropagation();
      e.preventDefault();
    }
  }

  function page(dir: 1 | -1) {
    el?.scrollBy({ left: dir * el.clientWidth * 0.8, behavior: "smooth" });
  }

  function focusin(e: FocusEvent) {
    (e.target as HTMLElement).scrollIntoView({ block: "nearest", inline: "nearest", behavior: "smooth" });
  }
</script>

<div class="wrap {className}" class:fade-start={!atStart} class:fade-end={!atEnd}>
  {#if !atStart}
    <button class="arrow start" tabindex="-1" aria-label="Scroll left" onclick={() => page(-1)}>
      <svg viewBox="0 0 24 24"><path d="M15 6l-6 6 6 6" /></svg>
    </button>
  {/if}
  <nav
    class="row"
    aria-label={label}
    bind:this={el}
    onscroll={update}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointerleave={up}
    onclickcapture={click}
    onfocusin={focusin}
  >
    {@render children()}
  </nav>
  {#if !atEnd}
    <button class="arrow end" tabindex="-1" aria-label="Scroll right" onclick={() => page(1)}>
      <svg viewBox="0 0 24 24"><path d="M9 6l6 6-6 6" /></svg>
    </button>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
    min-width: 0;
  }
  .row {
    display: flex;
    gap: 8px;
    overflow-x: auto;
    padding: 2px 2px 6px;
    scrollbar-width: none;
    scroll-behavior: smooth;
    /* A chip reached by controller or keyboard stops clear of the faded edge and its arrow. */
    scroll-padding-inline: 56px;
  }
  .row::-webkit-scrollbar {
    display: none;
  }
  .fade-start .row {
    mask-image: linear-gradient(to right, transparent 0, var(--media-black) 56px);
  }
  .fade-end .row {
    mask-image: linear-gradient(to left, transparent 0, var(--media-black) 56px);
  }
  .fade-start.fade-end .row {
    mask-image: linear-gradient(to right, transparent 0, var(--media-black) 56px, var(--media-black) calc(100% - 56px), transparent 100%);
  }
  /* Round buttons centred on the cards (the row's bottom padding left out), clear of the faded edge. */
  .arrow {
    position: absolute;
    top: calc(50% - 2px);
    transform: translateY(-50%);
    z-index: 2;
    width: 44px;
    height: 44px;
    border-radius: 50%;
    border: 1px solid var(--line);
    background: var(--surface-2);
    color: var(--text);
    box-shadow: 0 4px 16px color-mix(in srgb, var(--media-black) 55%, transparent);
    display: grid;
    place-items: center;
    padding: 0;
    cursor: pointer;
    transition:
      background var(--duration-fast),
      border-color var(--duration-fast),
      color var(--duration-fast);
  }
  .arrow:hover {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
  .arrow.start {
    left: var(--space-1);
  }
  .arrow.end {
    right: var(--space-1);
  }
  .arrow svg {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
