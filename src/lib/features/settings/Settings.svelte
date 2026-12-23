<script lang="ts">
  import BackButton from "$lib/ui/BackButton.svelte";
  import { onMount, tick, untrack } from "svelte";
  import { fly } from "svelte/transition";
  import type { SetupState } from "$lib/api/api";
  import { controls } from "$lib/input/controls.svelte";
  import { focusItem, focusSoon } from "$lib/input/focus";
  import { input } from "$lib/input/input.svelte";
  import { layer } from "$lib/input/layer";
  import { openLevel } from "$lib/input/layers";
  import { addons, hasSettings, watchAddons } from "./addons.svelte";
  import SettingsNav from "./SettingsNav.svelte";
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

  const level = openLevel();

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
{#if windowed}<div class="modal-scrim" style:z-index={level} onclick={onClose} role="presentation"></div>{/if}
<div class="settings" class:windowed class:measuring={!ready} class:showing-page={showingPage} style:--settings-fit="{fit}px" style:z-index={level + 1} role="dialog" aria-label="Settings"
  use:layer={{ level, first: phone && showingPage ? ".settings-page *" : ".settings .page.on" }}
  use:controls={{
    anywhere: true,
    // On a phone the page covers the list, wherever focus is (a touch leaves it nowhere).
    back: phone && showingPage ? { label: "Sections", run: backToList } : { label: "Close", run: onClose },
    menu: { run: onClose },
    prev: { label: "Sections", run: () => step(-1) },
    next: { run: () => step(1) },
  }}>
  <SettingsNav {pages} current={page} onOpen={openPage} {onClose} bind:el={side} />

  <div class="content" bind:this={content} use:controls={{ back: { label: "Sections", run: backToList } }}>
    <header>
      <BackButton class="phone-only" label="All settings" onclick={backToList} />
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
  :global(.back-button.phone-only) {
    display: none;
  }
  .content {
    overflow-y: auto;
    padding: 22px 32px 60px;
  }
  .content header {
    max-width: var(--settings-width, 640px);
    margin-bottom: 18px;
  }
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
  .settings.windowed > :global(.side) { overflow: hidden; }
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
    .settings.showing-page > :global(.side),
    .settings:not(.showing-page) .content {
      display: none;
    }
    :global(.back-button.phone-only) { display: grid; }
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
