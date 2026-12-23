<script lang="ts">
  import BackButton from "$lib/ui/BackButton.svelte";
  import { onMount, tick, untrack } from "svelte";
  import { fly } from "svelte/transition";
  import { inApp, type SetupState } from "$lib/api/api";
  import { controls } from "$lib/input/controls.svelte";
  import { focusItem, focusSoon } from "$lib/input/focus";
  import { input } from "$lib/input/input.svelte";
  import { layer } from "$lib/input/layer";
  import { updates } from "$lib/state/updater.svelte";
  import { addons, hasSettings, watchAddons } from "./addons.svelte";
  import BugReport from "./BugReport.svelte";
  import AboutPage from "./pages/AboutPage.svelte";
  import AchievementsPage from "./pages/AchievementsPage.svelte";
  import AddonPage from "./pages/AddonPage.svelte";
  import AddonsPage from "./pages/AddonsPage.svelte";
  import AppearancePage from "./pages/AppearancePage.svelte";
  import DownloadsPage from "./pages/DownloadsPage.svelte";
  import LibraryPage from "./pages/LibraryPage.svelte";
  import RommPage from "./pages/RommPage.svelte";
  import SavesPage from "./pages/SavesPage.svelte";
  import StorePage from "./pages/StorePage.svelte";
  import SyncPage from "./pages/SyncPage.svelte";

  let {
    setup,
    onClose,
    onConnectionChanged,
    initialPage,
  }: { setup: SetupState; onClose: () => void; onConnectionChanged: () => Promise<void>; initialPage?: string } = $props();

  // Sidebar order. Each page is its own component and loads its own settings when it opens.
  const PAGES = [
    { id: "appearance", label: "Appearance" },
    { id: "library", label: "Library" },
    // RomM has its own section for now (Pau 2026-12-07); later it moves to an Addon SDK.
    { id: "romm", label: "RomM" },
    { id: "saves", label: "Saves" },
    { id: "achievements", label: "Achievements" },
    { id: "store", label: "Store" },
    { id: "downloads", label: "Downloads" },
    { id: "addons", label: "Addons" },
    { id: "sync", label: "Sync" },
    { id: "about", label: "About" },
    { id: "report", label: "Report a bug" },
  ];

  let page = $state(untrack(() => initialPage) ?? "appearance");
  const pages = $derived([
    ...PAGES.map((p) => ({ ...p, group: "Settings" })),
    // Each Addon switched on that has settings of its own gets a page, under its own divider.
    ...(addons.list ?? [])
      .filter((a) => a.enabled && hasSettings(a))
      .map((a) => ({ id: `addon:${a.id}`, label: a.name, group: "Addons" })),
  ]);
  const navGroups = $derived(["Settings", "Addons"].filter((g) => pages.some((p) => p.group === g)));
  const current = $derived(pages.find((p) => p.id === page));
  // Phones: Settings opens on the list of sections; a section takes the whole screen, with a way back.
  const PHONE = "(max-width: 600px)";
  let phone = $state(false);
  let showingPage = $state(!!untrack(() => initialPage));
  function openPage(id: string) {
    page = id;
    showingPage = true;
    // With a controller, choosing a section goes into it (the page beside the list, or the page
    // that replaces it on a phone); Back returns to the list.
    if (input.mode !== "pointer") enterPage();
  }
  let content = $state<HTMLElement>();
  /** The first thing on the page has focus. */
  const enterPage = () => void tick().then(() => focusSoon([], { within: content }));
  /** Back inside a page goes to its entry in the list first; Back in the list closes Settings. */
  function backToList() {
    showingPage = false;
    void tick().then(() => focusItem(side?.querySelector<HTMLElement>(".page.on")));
  }
  /** The bumpers go through the sections from anywhere, and stay in the list or on the page. */
  function step(by: 1 | -1) {
    const next = pages[(pages.findIndex((p) => p.id === page) + by + pages.length) % pages.length];
    const inside = !!content?.contains(document.activeElement);
    page = next.id;
    if (inside) enterPage();
    else void tick().then(() => focusItem(side?.querySelector<HTMLElement>(".page.on")));
  }
  const version = $derived(updates.current || (inApp ? "…" : "preview"));

  onMount(() => {
    const offAddons = watchAddons();
    const phoneQuery = window.matchMedia(PHONE);
    const onPhoneChange = () => (phone = phoneQuery.matches);
    onPhoneChange();
    phoneQuery.addEventListener("change", onPhoneChange);
    return () => {
      phoneQuery.removeEventListener("change", onPhoneChange);
      offAddons();
    };
  });

  // A window over the app when it is wide enough and the section list fits in it unscrolled;
  // otherwise its own full screen, as before.
  let side = $state<HTMLElement>();
  let windowed = $state(false);
  let fit = $state(0);
  // Decided once the Addons' pages are in the list, so it never jumps from one form to the other.
  const ready = $derived(addons.list !== null || !!addons.error);
  function measure() {
    const el = side;
    if (!el || !ready) return;
    const css = getComputedStyle(el);
    const kids = [...el.children] as HTMLElement[];
    const gap = parseFloat(css.rowGap) || 0;
    const need = kids.reduce((h, k) => h + k.getBoundingClientRect().height, 0) + gap * Math.max(0, kids.length - 1) + parseFloat(css.paddingTop) + parseFloat(css.paddingBottom) + 2;
    const bar = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--titlebar")) || 0;
    fit = Math.ceil(need);
    windowed = innerWidth > 900 && need <= innerHeight - bar - 96;
  }
  $effect(() => {
    if (!side || !ready) return;
    const ro = new ResizeObserver(measure);
    for (const k of side.children) ro.observe(k);
    addEventListener("resize", measure);
    measure();
    return () => (ro.disconnect(), removeEventListener("resize", measure));
  });
</script>

<!-- Wide screens: a window over the app, which blurs behind it. Narrow: its own full screen. -->
{#if windowed}<div class="modal-scrim settings-scrim" onclick={onClose} role="presentation"></div>{/if}
<div class="settings" class:windowed class:measuring={!ready} class:showing-page={showingPage} style:--settings-fit="{fit}px" role="dialog" aria-label="Settings"
  use:layer={{ first: phone && showingPage ? ".settings-page *" : ".settings .page.on" }}
  use:controls={{
    anywhere: true,
    back: { label: "Close", run: onClose },
    menu: { run: onClose },
    prev: { label: "Sections", run: () => step(-1) },
    next: { run: () => step(1) },
  }}>
  <nav class="side" data-nav-region bind:this={side} aria-label="Settings sections">
    <header class="side-header">
      <h2>Settings</h2>
      <button class="btn ghost phone-only" onclick={onClose} data-nav-skip>Done</button>
    </header>
    <div class="pages">
      {#each navGroups as group}
        <div class="group" role="group" aria-label={group}>
          {#each pages.filter((p) => p.group === group) as p (p.id)}
          <button class="page" data-hint="Open" class:on={page === p.id} aria-current={page === p.id ? "page" : undefined} onclick={() => openPage(p.id)}>
            {p.label}<span class="chevron phone-only" aria-hidden="true">›</span>
          </button>
          {/each}
        </div>
      {/each}
    </div>
    <span class="version muted">Romora {version}</span>
  </nav>

  <div class="content" bind:this={content} use:controls={{ back: { label: "Sections", run: backToList } }}>
    <header>
      <BackButton class="phone-only" label="All settings" onclick={() => (showingPage = false)} />
      <h2>{current?.label}</h2>
      <button class="btn ghost" data-nav-skip onclick={onClose}>Done</button>
    </header>

    {#key page}
    <div class="settings-page" data-nav-region in:fly={{ y: 8, duration: 180 }}>
    {#if page === "appearance"}<AppearancePage />
    {:else if page === "library"}<LibraryPage {setup} />
    {:else if page === "romm"}<RommPage {setup} {onConnectionChanged} />
    {:else if page === "saves"}<SavesPage {setup} />
    {:else if page === "achievements"}<AchievementsPage />
    {:else if page === "store"}<StorePage />
    {:else if page === "downloads"}<DownloadsPage />
    {:else if page === "addons"}<AddonsPage {openPage} />
    {:else if page === "sync"}<SyncPage />
    {:else if page === "about"}<AboutPage />
    {:else if page === "report"}<BugReport />
    {:else if page.startsWith("addon:")}<AddonPage id={page.slice("addon:".length)} />
    {/if}
    </div>
    {/key}
  </div>
</div>


<style>

  .settings {
    z-index: 11;
    position: fixed;
    /* Fixed, so the body's safe-area padding doesn't apply: keep clear of the status bar,
       notches and the gesture bar here too. */
    inset: calc(var(--titlebar, 0px) + var(--safe-top)) var(--safe-right) 0 var(--safe-left);
    background: var(--bg);
    display: grid;
    grid-template-columns: 230px minmax(0, 1fr);
    /* Pages use the whole width they get (window or full screen), no empty band on the right. */
    --settings-width: none;
    animation: fade 0.15s ease-out;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 22px 14px;
    border-right: 1px solid var(--line);
    overflow-y: auto;
  }
  .side-header {
    padding: 0 12px;
  }
  .phone-only, :global(.back-button.phone-only) {
    display: none;
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .pages {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  /* The Addons' own pages sit after a divider, with no heading. */
  .group + .group { border-top: 1px solid var(--line); margin-top: 10px; padding-top: 10px; }
  .page {
    border: 0;
    background: transparent;
    text-align: left;
    padding: 10px 12px;
    border-radius: var(--radius-control);
    font-weight: 500;
    color: var(--muted);
    transition: background 0.15s, color 0.15s;
  }
  .page:hover {
    color: var(--text);
  }
  .page.on {
    background: var(--surface);
    color: var(--text);
  }
  .version {
    margin-top: auto;
    padding: 0 12px;
    font-size: var(--font-caption);
  }
  .content {
    overflow-y: auto;
    padding: 22px 32px 60px;
  }
  .content header {
    max-width: var(--settings-width, 640px);
    margin-bottom: 18px;
  }
  .settings-scrim { z-index: 10; }
  .settings.windowed {
    inset: calc(var(--titlebar, 0px) + 48px) 48px 48px;
    margin: auto;
    width: min(1080px, calc(100% - 96px));
    height: min(max(780px, var(--settings-fit)), calc(100% - 96px - var(--titlebar, 0px)));
    border: 1px solid var(--line);
    border-radius: var(--radius-dialog);
    overflow: hidden;
    box-shadow: 0 24px 64px color-mix(in srgb, var(--media-black) 45%, transparent);
  }
  .settings.windowed .side { overflow: hidden; }
  .settings.measuring { visibility: hidden; }
  @media (max-width: 700px) {
    .settings {
      grid-template-columns: 190px minmax(0, 1fr);
    }
    .content {
      padding: 18px 20px 60px;
    }
  }
  /* Phones: one screen at a time. The section list first, in big rows grouped like the
     sidebar; a section then fills the screen with a back button. Labels sit above their
     controls so nothing is squeezed, and every control is a comfortable touch target. */
  @media (max-width: 600px) {
    .settings {
      grid-template-columns: minmax(0, 1fr);
    }
    .settings.showing-page .side,
    .settings:not(.showing-page) .content {
      display: none;
    }
    .phone-only {
      display: inline-flex;
    }
    :global(.back-button.phone-only) { display: grid; }
    .side {
      border-right: 0;
      padding: 14px 16px calc(24px + var(--safe-bottom));
      gap: 14px;
    }
    .side-header {
      padding: 0 2px;
    }
    .pages {
      gap: 18px;
    }
    .group {
      gap: 0;
      background: var(--surface);
      border-radius: var(--radius-card);
      overflow: hidden;
    }
    .group + .group { border-top: 0; margin-top: 0; padding-top: 0; }
    .page {
      display: flex;
      justify-content: space-between;
      align-items: center;
      min-height: 52px;
      padding: 0 16px;
      border-radius: 0;
      color: var(--text);
      border-top: 1px solid var(--line);
    }
    .chevron {
      color: var(--muted);
      font-size: var(--font-title);
    }
    .page.on {
      background: transparent;
    }
    .version {
      margin-top: 4px;
      padding: 0 2px;
    }
    .content {
      padding: 10px 16px calc(40px + var(--safe-bottom));
    }
    .content header {
      position: sticky;
      top: -10px;
      z-index: 1;
      margin: -10px -16px 14px;
      padding: 10px 8px 10px 4px;
      background: var(--bg);
      justify-content: flex-start;
      gap: 4px;
    }
    .content header h2 {
      flex: 1;
    }
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }
  h2 {
    margin: 0;
    font-size: var(--font-title);
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
</style>
