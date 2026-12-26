<script lang="ts">
  // The bar at the top: the tabs, search, RomM's state, refresh and settings. On a phone the tabs
  // move to the foot of the screen. The controller's buttons for them are in the hint bar only.
  import { tick } from "svelte";
  import { slide } from "svelte/transition";
  import { input } from "$lib/input/input.svelte";
  import { platform } from "$lib/platform/platform.svelte";
  import { activeCount } from "$lib/state/downloads.svelte";
  import { refresh, refreshAll } from "$lib/state/refresh.svelte";
  import { romm } from "$lib/state/rommStatus.svelte";
  import { openSettings } from "$lib/state/settingsWindow.svelte";
  import { lib } from "$lib/state/state.svelte";
  import Logo from "$lib/ui/Logo.svelte";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import Icon from "$lib/ui/Icon.svelte";
  import { TABS, type Tab } from "./tabs";

  let { tab, query, inert = false, onTab, onSearch, onClear }: {
    tab: Tab;
    /** The search the open tab is filtered by. */
    query: string;
    inert?: boolean;
    onTab: (tab: Tab) => void;
    onSearch: () => void;
    onClear: () => void;
  } = $props();

  const rommLabel = $derived(
    romm.state === "ok" ? "RomM connected" : romm.state === "error" ? "RomM not connected" : "Checking RomM…",
  );

  // On a console (a handheld, or a controller in use) RomM is only its dot, whose colour says it all.
  // A press spells it out for a moment; another one then opens its settings.
  let wide = $state(0);
  const dotOnly = $derived(input.mode === "pad" || (platform.info.os === "android" && wide > 600));
  /** A handheld's screen: search is only its magnifier too (View opens it), so the bar has air. */
  const small = $derived(dotOnly && wide > 600 && wide <= 1000);
  let spelled = $state(false);
  $effect(() => {
    if (!spelled) return;
    const timer = setTimeout(() => (spelled = false), 4_000);
    return () => clearTimeout(timer);
  });
  function pressRomm() {
    if (dotOnly && !spelled) spelled = true;
    else openSettings("romm");
  }

  const mac = $derived(platform.info.os === "macos");
  let navEl = $state<HTMLElement>();
  let ind = $state({ x: 0, y: 0, w: 0, h: 0, ready: false });

  /** Slide the indicator under the active tab (the logo tile counts as the Play tab). */
  async function place() {
    await tick();
    const el = navEl?.querySelector<HTMLElement>(`[data-tab="${tab}"]`);
    if (!el || !navEl) return;
    const a = el.getBoundingClientRect();
    const b = navEl.getBoundingClientRect();
    ind = { x: a.left - b.left, y: a.top - b.top, w: a.width, h: a.height, ready: true };
  }

  $effect(() => {
    void tab;
    void input.mode;
    place();
  });

  $effect(() => {
    if (!navEl) return;
    const ro = new ResizeObserver(() => place());
    ro.observe(navEl);
    return () => ro.disconnect();
  });
</script>

<svelte:window bind:innerWidth={wide} />

<header data-tauri-drag-region {inert} class:small>
  <nav class="tabs" data-nav-bar data-nav-region aria-label="Sections" bind:this={navEl}>
    <span
      class="indicator"
      class:ready={ind.ready}
      style="transform: translate({ind.x}px, {ind.y}px); width: {ind.w}px; height: {ind.h}px"
    ></span>
    <span class="brand" aria-hidden="true"><Logo class="mark" /></span>
    {#each TABS as t (t.id)}
      <button
        class="tab"
        data-tab={t.id}
        class:on={tab === t.id}
        aria-current={tab === t.id ? "page" : undefined}
        aria-label={t.id === "downloads" && activeCount() ? `Downloads, ${activeCount()} running` : t.label}
        onclick={() => onTab(t.id)}
      >
        <Icon name={t.icon} weight={1.8} />
        <span class="label">{t.label}</span>
        {#if t.id === "downloads" && activeCount() > 0}<span class="count">{activeCount()}</span>{/if}
      </button>
    {/each}
  </nav>
  <div class="tools" data-nav-bar data-nav-region>
    <div class="search">
      <button class="field trigger" onclick={onSearch} aria-label="Search games, ports and emulators" title="Search">
        <Icon name="search" weight={1.8} />
        <span class="label" class:muted={!query}>{query || "Search"}</span>
        {#if input.mode !== "pad" && !query}<kbd>{mac ? "⌘" : "Ctrl"} K</kbd>{/if}
      </button>
      {#if query}
        <button class="clear clear-field" onclick={onClear} aria-label="Clear search" title="Clear search">
          <Icon name="close" weight={1.8} />
        </button>
      {/if}
    </div>
    {#if romm.state !== "off"}
      <!-- Is RomM reachable and signed in? Opens Settings › RomM, which says more. -->
      <button class="btn ghost romm-status" class:dot={dotOnly && !spelled} class:spelled onclick={pressRomm} title={romm.message || rommLabel} aria-label={`${rommLabel}. ${romm.message}`}>
        <StatusDot state={romm.state} />
        {#if !dotOnly}<span class="label">RomM</span>{:else if spelled}<span class="label" transition:slide={{ axis: "x", duration: 180 }}>{rommLabel}</span>{/if}
      </button>
    {/if}
    <button class="btn ghost square" onclick={() => refreshAll()} title="Refresh the library and reconnect to RomM" aria-label="Refresh library" aria-busy={refresh.running}>
      <Icon name="refresh" size="20px" weight={1.8} spin={refresh.running || lib.loading} />
    </button>
    <button class="btn ghost square" onclick={() => openSettings()} title="Settings" aria-label="Settings">
      <Icon name="settings" size="20px" weight={1.8} />
    </button>
  </div>
</header>

<style>
  :global(.home-screen) header { flex: none; margin-bottom: 0; }
  /* One row at every width: the tabs keep their size, the tools take what is left and the
     search field shrinks, then folds to an icon (container query on .tools). */
  header {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 18px;
    margin-bottom: 26px;
    /* On every tab where Home has it: out to the page's --side (Shell.svelte), scrollbar or not. */
    margin-left: calc(var(--side) - var(--edge));
    margin-right: calc(var(--side) + var(--edge) + 100% + var(--safe-left) + var(--safe-right) - 100vw);
  }
  /* Narrow screens: an open game or port takes the whole height. */
  @media (max-width: 800px) {
    :global(.home-focused) header { display: none; }
  }
  .brand :global(.mark) {
    height: 30px;
    display: block;
  }
  .tabs {
    position: relative;
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .indicator {
    position: absolute;
    top: 0;
    left: 0;
    border-radius: 999px;
    background: var(--surface-2);
    pointer-events: none;
    visibility: hidden;
  }
  .indicator.ready {
    visibility: visible;
    transition:
      transform 0.38s cubic-bezier(0.3, 0.8, 0.25, 1),
      width 0.38s cubic-bezier(0.3, 0.8, 0.25, 1),
      height 0.38s cubic-bezier(0.3, 0.8, 0.25, 1),
      border-radius 0.38s;
  }
  .tab {
    position: relative;
    z-index: 1;
    border: 0;
    background: transparent;
  }
  /* An opaque tile, like the app icon: dark with a green dot, or green when Play is open.
     The sliding highlight tucks in behind it. */
  .brand {
    z-index: 2;
    padding: 8px;
    margin-right: 10px;
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    display: inline-flex;
  }
  .tab {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    border-radius: 999px;
    padding: 9px 18px;
    font-weight: 600;
    color: var(--muted);
    transition: color 0.25s;
  }
  .tab:hover,
  .tab:focus-visible,
  .tab.on {
    color: var(--text);
  }
  .tab {
    white-space: nowrap;
  }
  /* Over Home's wallpaper: full strength, so the picture needs little shade behind them. */
  :global(.home-screen) .tab,
  :global(.home-screen) .tools > .btn,
  :global(.home-screen) .small .trigger { color: var(--text); }
  .count {
    display: inline-grid;
    place-items: center;
    min-width: 20px;
    height: 20px;
    padding: 0 6px;
    margin-left: 6px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: var(--font-xs);
    font-weight: 700;
    vertical-align: 1px;
  }
  .tools {
    container: tools / inline-size;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 6px;
    min-width: 0;
  }
  .tools > .btn {
    flex: none;
  }
  .romm-status {
    gap: 7px;
    height: 40px; /* as tall as the square buttons beside it */
    padding: 0 12px;
    font-size: var(--font-caption);
    font-weight: 600;
    color: var(--muted);
  }
  .romm-status .label { white-space: nowrap; }
  /* Hardly more than the dot itself; a finger has the whole height of the bar, and some at the sides. */
  .romm-status.dot { position: relative; width: 20px; padding: 0; justify-content: center; }
  .romm-status.dot::after { content: ""; position: absolute; inset: 0 -6px; }
  @container tools (max-width: 300px) {
    .romm-status:not(.spelled) .label { display: none; }
  }
  .search {
    position: relative;
    flex: 0 1 240px;
    min-width: 0;
  }
  /* Too little room for a field: just the magnifier, same size as the buttons beside it. */
  @container tools (max-width: 230px) {
    .search {
      flex: none;
    }
    .trigger {
      padding: 10px;
      gap: 0;
    }
    .trigger .label,
    .trigger kbd,
    .clear {
      display: none;
    }
    .search:has(.clear) .trigger {
      padding-right: 10px;
      border-color: var(--accent);
    }
  }
  .small .search { flex: none; }
  .small .trigger { padding: 10px; border-color: transparent; background: transparent; cursor: pointer; }
  .small .trigger .label, .small .clear { display: none; }
  .small .search:has(.clear) .trigger { padding-right: 10px; border-color: var(--accent); }
  .small .tools { gap: 10px; }
  .small .tabs { gap: 8px; }
  .trigger {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    text-align: left;
    cursor: text;
  }
  .trigger:hover {
    border-color: var(--faint);
  }
  .trigger, .clear { color: var(--muted); }
  .trigger .label:not(.muted) { color: var(--text); }
  .trigger .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .search:has(.clear) .trigger {
    padding-right: 40px;
  }
  .clear {
    position: absolute;
    right: 4px;
    top: 50%;
    transform: translateY(-50%);
  }
  kbd {
    font: inherit;
    font-size: var(--font-xs);
    font-weight: 600;
    color: var(--muted);
    background: var(--surface-2);
    border-radius: var(--radius-xs);
    padding: 2px 6px;
  }
  .square {
    padding: 10px;
  }
  @media (max-width: 900px) {
    .tab:not(.on) .label { display: none; }
    .tab { padding: 10px 14px; }
  }
  @media (pointer: coarse) {
    kbd {
      display: none;
    }
  }
  @media (max-width: 600px) {
    header {
      grid-template-columns: 1fr;
      gap: 12px;
    }
    .brand :global(.mark) {
      height: 26px;
    }
    .search {
      flex: 1;
    }
    /* Phones: the sections live in a bar along the bottom, in thumb reach; search, refresh
       and settings stay on top. */
    .tabs {
      position: fixed;
      left: 0;
      right: 0;
      bottom: 0;
      z-index: 25; /* above sticky bars in the page, below dialogs */
      justify-content: space-around;
      gap: 0;
      padding: 6px 8px calc(6px + var(--safe-bottom));
      background: color-mix(in srgb, var(--surface) 92%, transparent);
      backdrop-filter: blur(16px);
      border-top: 1px solid var(--line);
    }
    /* Settings is its own screen: the bar steps aside while it is open. */
    :global(body:has(.settings)) .tabs {
      display: none;
    }
    .tabs .brand {
      display: none;
    }
    .tab {
      flex: 1;
      flex-direction: column;
      gap: 3px;
      padding: 7px 4px;
      border-radius: var(--radius);
      font-size: var(--font-2xs);
    }
    .tab .label {
      display: block;
    }
    /* Home in the thumb's middle: Store, Library, Home, Downloads. */
    .tab[data-tab="store"] { order: 1; }
    .tab[data-tab="library"] { order: 2; }
    .tab[data-tab="play"] { order: 3; }
    .tab[data-tab="downloads"] { order: 4; }
    .tab .count {
      position: absolute;
      top: 2px;
      left: calc(50% + 6px);
      margin: 0;
    }
  }
</style>
