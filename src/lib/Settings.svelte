<script lang="ts">
  import StorageUsage from "./StorageUsage.svelte";
  import { onMount } from "svelte";
  import { fly } from "svelte/transition";
  import Logo from "./Logo.svelte";
  import { api, onCatalogChanged, type AddonKind, type AddonListing, type AddonPreview, type AddonView, type ArtworkSettings, type BiosSource, type ConflictPolicy, type SaveChoice, type SaveTarget, type SetupState, type WindowMode } from "./api";
  import { artworkChanged } from "./artwork.svelte";
  import { focusFirst, onAction, pad } from "./gamepad.svelte";
  import { prefs, savePrefs, storeSectionInfo, type ButtonLayout, type Theme, type HomeArtShape, type ArtFit } from "./prefs.svelte";
  import GithubAccount from "./GithubAccount.svelte";
  import RetroAchievementsAccount from "./RetroAchievementsAccount.svelte";
  import SyncSettings from "./SyncSettings.svelte";
  import { github } from "./github.svelte";
  import { setSyncEnabled, sync } from "./settingsSync.svelte";
  import HintBar from "./HintBar.svelte";
  import FolderList from "./FolderList.svelte";
  import BugReport from "./BugReport.svelte";
  import SourceOrder from "./SourceOrder.svelte";
  import { ICON_CREDIT } from "./consoles";
  import { checkNow, download, restart, updates } from "./updater.svelte";
  import { platform } from "./platform.svelte";
  import { inApp, openUrl, pickFolder } from "./api";
  import SourceManager from "./SourceManager.svelte";
  import ConfirmButton from "./ConfirmButton.svelte";
  import { moveItem } from "./sources";
  import RevealModeControl from "./RevealModeControl.svelte";
  import { libraryGroups } from "./libraryGroups";

  const layouts: { id: ButtonLayout; label: string }[] = [
    { id: "auto", label: "Auto" },
    { id: "xbox", label: "Xbox" },
    { id: "playstation", label: "PlayStation" },
    { id: "switch", label: "Switch" },
  ];

  const themes: { id: Theme; label: string }[] = [
    { id: "dark", label: "Dark" },
    { id: "light", label: "Light" },
  ];
  const homeOptions: { key: "homeTitleMode" | "homeConsoleMode" | "homeTagMode" | "homeActionsMode"; label: string }[] = [
    { key: "homeTitleMode", label: "Title" },
    { key: "homeConsoleMode", label: "Console" },
    { key: "homeTagMode", label: "Port / Emulator" },
    { key: "homeActionsMode", label: "Info and delete" },
  ];

  const policies: { id: ConflictPolicy; label: string; hint: string }[] = [
    { id: "keep_newest", label: "Newest", hint: "Keep whichever save was made last." },
    { id: "keep_local", label: "This device", hint: "Keep this device's save; RomM's goes to a backup." },
    { id: "keep_remote", label: "RomM", hint: "Keep RomM's save; this device's goes to a backup." },
    { id: "ask", label: "Ask me", hint: "Leave both and ask in the Saves tab." },
  ];
  let policy = $state<ConflictPolicy>("keep_newest");
  let biosSource = $state<BiosSource>("romm");
  let biosRomm = $state(false);
  async function setBiosSource(s: BiosSource) {
    const before = biosSource;
    biosSource = s;
    try {
      await api.setBiosSource(s);
    } catch {
      biosSource = before;
    }
  }
  const windowModes: { id: WindowMode; label: string; hint: string }[] = [
    { id: "fullscreen", label: "Fullscreen", hint: "Games take over the whole screen." },
    { id: "borderless", label: "Borderless", hint: "Games fill the screen in a window without borders, so switching apps is quick." },
    { id: "windowed", label: "Windowed", hint: "Games open in a normal window." },
  ];
  let windowMode = $state<WindowMode>("fullscreen");
  async function setWindowMode(m: WindowMode) {
    const before = windowMode;
    windowMode = m;
    try {
      await api.setWindowMode(m);
    } catch {
      // Only undo when no later choice has replaced this one.
      if (windowMode === m) windowMode = before;
    }
  }
  let artwork = $state<ArtworkSettings>({ order: ["local", "romm", "libretro"], online: true });
  let artworkError = $state("");
  let artworkSaving = $state(false);
  let artworkLoaded = $state(false);
  let hasRommSource = $state(false);
  const artworkLabels = { local: "Beside the game file", romm: "RomM", libretro: "Libretro thumbnails" };
  async function saveArtwork(next: ArtworkSettings) {
    if (artworkSaving || !artworkLoaded) return;
    const before = artwork;
    artwork = next;
    artworkSaving = true;
    artworkError = "";
    try {
      await api.setArtworkSettings(next);
      void artworkChanged();
    } catch (error) {
      artwork = before;
      artworkError = String(error);
    } finally {
      artworkSaving = false;
    }
  }
  function reorderArtwork(index: number, direction: -1 | 1) {
    const order = moveItem(artwork.order, index, direction);
    if (order !== artwork.order) void saveArtwork({ ...artwork, order });
  }
  function toggleOnlineArtwork() {
    void saveArtwork({ ...artwork, online: !artwork.online });
  }
  let clearingArtwork = $state(false);
  let artworkCacheNote = $state("");
  async function clearArtworkCache() {
    clearingArtwork = true;
    artworkCacheNote = "";
    try {
      const freed = await api.clearArtworkCache();
      artworkCacheNote = `Cleared ${formatBytes(freed)}. Covers download again as games come into view.`;
      await artworkChanged();
    } catch (error) {
      artworkCacheNote = `Couldn't clear the artwork cache: ${error}`;
    } finally {
      clearingArtwork = false;
    }
  }
  function formatBytes(n: number) {
    if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
    if (n >= 1e6) return `${(n / 1e6).toFixed(1)} MB`;
    return `${Math.round(n / 1e3)} KB`;
  }

  // Backups per save file, and what to do when a save has to be converted for another emulator.
  let syncingAll = $state(false);
  let syncAllNote = $state("");
  async function syncAll() {
    syncingAll = true;
    syncAllNote = "";
    try {
      const r = await api.syncAllSaves();
      const parts = [];
      if (r.uploaded.length) parts.push(`${r.uploaded.length} sent to RomM`);
      if (r.downloaded.length) parts.push(`${r.downloaded.length} brought here`);
      if (r.errors.length) parts.push(`${r.errors.length} failed (retry in Downloads)`);
      syncAllNote = parts.length ? parts.join(" · ") : "Everything is in sync";
    } catch (e) {
      syncAllNote = String(e);
    } finally {
      syncingAll = false;
    }
  }
  let backupsPerSave = $state(5);
  let saveConversion = $state<SaveChoice>("ask");
  const backupCounts = [1, 3, 5, 10, 20];
  const conversions: { id: SaveChoice; label: string; hint: string }[] = [
    { id: "ask", label: "Ask", hint: "Romora asks before the game starts." },
    { id: "replace", label: "Convert", hint: "Converted, and the old file moves to Backups." },
    { id: "keep", label: "Keep both", hint: "Converted, and the old file stays as its own save." },
    { id: "new_save", label: "New save", hint: "Never converted: the game starts a new save and the old one stays as it is." },
  ];
  async function setBackups(n: number) {
    const before = backupsPerSave;
    backupsPerSave = n;
    try {
      await api.setBackupsPerSave(n);
    } catch {
      backupsPerSave = before;
    }
  }
  async function setConversion(c: SaveChoice) {
    const before = saveConversion;
    saveConversion = c;
    try {
      await api.setSaveConversion(c);
    } catch {
      saveConversion = before;
    }
  }

  async function setPolicy(id: ConflictPolicy) {
    const before = policy;
    policy = id;
    try {
      await api.setConflictPolicy(id);
    } catch {
      policy = before;
    }
  }

  // Addons: where ports and emulators come from. Each refreshes on its own; one failing
  // never stops the others.
  let addonList = $state<AddonView[] | null>(null);
  let addonBusy = $state("");
  let addonError = $state("");
  let addonFrom = $state("");
  let addonPreview = $state<AddonPreview | null>(null);
  let directory = $state<AddonListing[] | null>(null);
  let directoryError = $state("");
  let adding = $state(false);
  let addingAddress = $state(false);
  /** The one thing worth saying about an Addon in the list, when something is wrong. */
  function addonIssue(a: AddonView): string | null {
    if (a.problem) return "Can't load";
    if (a.sign_in && !a.sign_in.account) return "Not signed in";
    if (a.fields.some((f) => f.required && !f.value && !f.set)) return "Needs setting up";
    if (a.report.error) return "Couldn't refresh";
    if (a.update_error) return "Couldn't update";
    return null;
  }
  let checking = $state<string | null>(null);
  let checkNote = $state<Record<string, { ok: boolean; text: string }>>({});
  async function checkAddon(id: string) {
    checking = id;
    try {
      const r = await api.checkAddon(id);
      checkNote[id] = { ok: r.ok, text: r.message };
    } catch (e) {
      checkNote[id] = { ok: false, text: String(e) };
    } finally {
      checking = null;
    }
  }
  /** RomM lives in its own Settings section, not in the Addons list. */
  const isRomm = (a: AddonView) => a.id.startsWith("romm");
  const addonsShown = $derived((addonList ?? []).filter((a) => !isRomm(a)));
  const hasSettings = (a: AddonView) => !!a.sign_in || a.fields.length > 0;
  /** A folder field holds one folder per line: an Addon can read several. */
  const folders = (v: string) => v.split("\n").map((x) => x.trim()).filter(Boolean);
  async function addFolder(a: AddonView, fieldId: string, value: string) {
    const path = await pickFolder();
    if (path && !folders(value).includes(path)) addonDo(a.id, () => api.setAddonField(a.id, fieldId, [...folders(value), path].join("\n")));
  }
  function removeFolder(a: AddonView, fieldId: string, value: string, path: string) {
    addonDo(a.id, () => api.setAddonField(a.id, fieldId, folders(value).filter((x) => x !== path).join("\n")));
  }
  const kindLabels: Record<AddonKind, string> = { ports: "Ports", emulators: "Emulators", roms: "Games", bios: "BIOS", saves: "Saves", artwork: "Covers" };
  async function addBuiltin(kind: "romm" | "folder") {
    let path: string | undefined;
    if (kind === "folder") {
      path = (await pickFolder()) ?? undefined;
      if (!path) return;
    }
    const before = addonBusy;
    await addonDo("add", async () => {
      const v = await api.addBuiltinAddon(kind, path);
      openPage(`addon:${v.id}`);
    });
    adding = before === "" ? false : adding;
  }
  let prereleases = $state(false);
  async function addonDo(what: string, job: () => Promise<AddonView[] | AddonView | void>) {
    addonBusy = what;
    addonError = "";
    try {
      const out = await job();
      if (Array.isArray(out)) addonList = out;
      else addonList = await api.addons();
    } catch (error) {
      addonError = String(error);
    } finally {
      addonBusy = "";
    }
  }
  async function previewAddon(from = addonFrom) {
    addonFrom = from;
    addonPreview = null;
    await addonDo("preview", async () => {
      addonPreview = await api.previewAddon(from.trim());
    });
  }
  async function addFromDirectory(from: string) {
    await addonDo("install", async () => {
      const v = await api.installAddon(from);
      // One that needs a sign-in or a key opens on its settings.
      if (v.sign_in || v.fields.length) openPage(`addon:${v.id}`);
    });
  }
  async function installAddon() {
    await addonDo("install", () => api.installAddon(addonFrom.trim()));
    if (!addonError) {
      addonPreview = null;
      adding = false;
      addonFrom = "";
    }
  }
  async function pickAddonFile() {
    const path = await pickFolder();
    if (path) await previewAddon(path);
  }
  async function togglePrereleases() {
    prereleases = !prereleases;
    try {
      await api.setPrereleases(prereleases);
    } catch {
      prereleases = !prereleases;
    }
  }
  function when(seconds: number) {
    const d = new Date(seconds * 1000);
    const ago = (Date.now() - d.getTime()) / 1000;
    if (ago < 60) return "just now";
    if (ago < 3600) return `${Math.round(ago / 60)} min ago`;
    if (ago < 86_400 && d.getDate() === new Date().getDate()) return `today at ${d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })}`;
    return d.toLocaleDateString(undefined, { day: "numeric", month: "short", year: "numeric" });
  }

  function set<K extends keyof typeof prefs>(key: K, value: (typeof prefs)[K]) {
    prefs[key] = value;
    savePrefs();
  }

  /** Store sections: show or hide one, or move it up or down. */
  function toggleStoreSection(index: number) {
    set("storeSections", prefs.storeSections.map((s, i) => (i === index ? { ...s, on: !s.on } : s)));
  }
  function moveStoreSection(index: number, direction: -1 | 1) {
    const list = [...prefs.storeSections];
    const to = index + direction;
    if (to < 0 || to >= list.length) return;
    [list[index], list[to]] = [list[to], list[index]];
    set("storeSections", list);
  }

  function setLayout(id: ButtonLayout) {
    prefs.buttonLayout = id;
    savePrefs();
  }

  onMount(() => {
    if (setup.can_pick_folder)
      api.biosSetup().then((b) => ((biosSource = b.source), (biosRomm = b.romm_available))).catch(() => {});
    if (platform.info.os !== "android" && platform.info.os !== "ios") api.windowMode().then((m) => (windowMode = m)).catch(() => {});
    if (setup.saves_sync_supported)
      api
        .syncSettings()
        .then((s) => {
          policy = s.conflict_policy;
          backupsPerSave = s.backups_per_file;
          saveConversion = s.save_conversion;
        })
        .catch(() => {});
    api.listSources().then((sources) => (hasRommSource = sources.some((source) => source.kind === "romm"))).catch(() => {});
    api.addons().then((a) => (addonList = a)).catch((e) => (addonError = String(e)));
    api.addonDirectory().then((d) => (directory = d)).catch((e) => (directoryError = String(e)));
    api.prereleases().then((on) => (prereleases = on)).catch(() => {});
    const offCatalog = onCatalogChanged(() => api.addons().then((a) => (addonList = a)).catch(() => {}));
    api.artworkSettings().then((settings) => (artwork = settings)).catch((error) => (artworkError = String(error))).finally(() => (artworkLoaded = true));
    const previous = document.activeElement as HTMLElement | null;
    queueMicrotask(() => focusFirst());
    const phoneQuery = window.matchMedia(PHONE);
    const onPhoneChange = () => (phone = phoneQuery.matches);
    onPhoneChange();
    phoneQuery.addEventListener("change", onPhoneChange);
    const off = onAction((a) => {
      if (a === "back" && phone && showingPage) {
        showingPage = false;
        return true;
      }
      if (a === "back" || a === "menu") {
        onClose();
        return true;
      }
    });
    return () => {
      phoneQuery.removeEventListener("change", onPhoneChange);
      offCatalog();
      off();
      previous?.focus({ preventScroll: true });
    };
  });

  let {
    setup,
    onClose,
    onSourcesChanged = () => {},
  }: { setup: SetupState; onClose: () => void; onSourcesChanged?: (count: number) => void | Promise<void> } = $props();

  async function sourceListChanged(sources: import("./api").SourceInfo[]) {
    hasRommSource = sources.some((source) => source.kind === "romm");
    if (!hasRommSource) saveTarget = "folder";
    await onSourcesChanged(sources.length);
  }

  let page = $state("appearance");
  const pages = $derived(
    [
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
      // Each Addon switched on that has settings of its own gets a page, under its own divider.
      ...addonsShown.filter((a) => a.enabled && hasSettings(a)).map((a) => ({ id: `addon:${a.id}`, label: a.name, group: "Addons" })),
    ].map((p: { id: string; label: string; group?: string }) => ({ ...p, group: p.group ?? "Settings" })),
  );
  const navGroups = $derived(["Settings", "Addons"].filter((g) => pages.some((p) => p.group === g)));
  /** The Addon whose own settings page is open. */
  const pageAddon = $derived(
    page === "romm" ? (addonList?.find(isRomm) ?? null) : page.startsWith("addon:") ? (addonList?.find((a) => `addon:${a.id}` === page) ?? null) : null,
  );
  const addonNames = $derived(Object.fromEntries((addonList ?? []).map((a) => [a.id, a.name])));
  // Phones: Settings opens on the list of sections; a section takes the whole screen, with a way back.
  const PHONE = "(max-width: 600px)";
  let phone = $state(false);
  let showingPage = $state(false);
  function openPage(id: string) {
    page = id;
    showingPage = true;
  }
  const rommAvailable = $derived(setup.saves_sync_supported);
  const isAndroid = $derived(platform.info.os === "android");
  let saveTarget = $state<SaveTarget>("romm");
  $effect.pre(() => {
    saveTarget = setup.saves_sync_supported ? setup.save_target : "folder";
  });

  async function setTarget(t: SaveTarget) {
    if (t === "romm" && !setup.saves_sync_supported) return;
    const before = saveTarget;
    saveTarget = t;
    try {
      await api.setSaveTarget(t);
    } catch {
      saveTarget = before;
    }
  }
  const version = $derived(updates.current || (inApp ? "…" : "preview"));

  async function openLink(url: string) {
    if (!inApp) return void window.open(url, "_blank", "noopener");
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  }

</script>

<div class="settings" class:showing-page={showingPage} aria-label="Settings" data-nav-scope>
  <nav class="side" aria-label="Settings sections">
    <header class="side-header">
      <h2>Settings</h2>
      <button class="btn ghost phone-only" onclick={onClose}>Done</button>
    </header>
    <div class="pages">
      {#each navGroups as group}
        <div class="group" role="group" aria-label={group}>
          {#each pages.filter((p) => p.group === group) as p (p.id)}
          <button class="page" class:on={page === p.id} aria-current={page === p.id ? "page" : undefined} onclick={() => openPage(p.id)}>
            {p.label}<span class="chevron phone-only" aria-hidden="true">›</span>
          </button>
          {/each}
        </div>
      {/each}
    </div>
    <span class="version muted">Romora {version}</span>
  </nav>

  <div class="content">
    <header>
      <button class="btn ghost back phone-only" aria-label="All settings" onclick={() => (showingPage = false)}>‹</button>
      <h2>{pages.find((p) => p.id === page)?.label ?? pageAddon?.name}</h2>
      <button class="btn ghost" onclick={onClose}>Done</button>
    </header>

    {#key page}
    <div class="pane" in:fly={{ y: 8, duration: 180 }}>
    {#if page === "appearance"}
    <section class="appearance-controls">
      <div class="appearance-row">
        <span>Theme</span>
        <div class="segmented two" role="radiogroup" aria-label="Theme">
          {#each themes as t (t.id)}
            <button role="radio" aria-checked={prefs.theme === t.id} class:on={prefs.theme === t.id} onclick={() => set("theme", t.id)}>{t.label}</button>
          {/each}
        </div>
      </div>
      <!-- Which controller's buttons the hints show; Auto follows the pad that's connected. -->
      <div class="appearance-row">
        <span>Button icons</span>
        <div class="segmented four" role="radiogroup" aria-label="Button icons">
          {#each layouts as l (l.id)}
            <button role="radio" aria-label={l.label} title={l.label} aria-checked={prefs.buttonLayout === l.id} class:on={prefs.buttonLayout === l.id} onclick={() => setLayout(l.id)}
              >{#if l.id === "playstation"}<span class="wide">{l.label}</span><span class="narrow">PS</span>{:else}{l.label}{/if}</button
            >
          {/each}
        </div>
      </div>
    </section>
    <section class="appearance-controls">
      <h3 class="section-title">Game grid</h3>
      <div class="appearance-row">
        <span>Artwork shape</span>
        <div class="segmented two" role="radiogroup" aria-label="Artwork shape">
          {#each [{ id: "portrait", label: "Portrait" }, { id: "square", label: "Square" }] as shape}
            <button role="radio" aria-checked={prefs.homeArtShape === shape.id} class:on={prefs.homeArtShape === shape.id} onclick={() => set("homeArtShape", shape.id as HomeArtShape)}>{shape.label}</button>
          {/each}
        </div>
      </div>
      <div class="appearance-row">
        <span title="If artwork doesn't fit the card">Artwork fit</span>
        <div class="segmented three" role="radiogroup" aria-label="If artwork doesn't fit">
          {#each [{ id: "crop", label: "Crop", hint: "Fill the card, trimming the edges" }, { id: "frame", label: "Keep layout", hint: "Same card shape, with bars around the art" }, { id: "adapt", label: "Adapt", hint: "The card follows the art's own shape" }] as fit}
            <button role="radio" title={fit.hint} aria-checked={prefs.artFit === fit.id} class:on={prefs.artFit === fit.id} onclick={() => set("artFit", fit.id as ArtFit)}>{fit.label}</button>
          {/each}
        </div>
      </div>
      <div class="appearance-row">
        <label for="games-per-row">Per row · {prefs.perRow}</label>
        <input id="games-per-row" class="slider" type="range" min="2" max="10" step="1" aria-label="Games per row" value={prefs.perRow} oninput={(e) => set("perRow", Number(e.currentTarget.value))} />
      </div>
      {#each homeOptions as option (option.key)}
        <RevealModeControl label={option.label} value={prefs[option.key]} onchange={(value) => set(option.key, value)} />
      {/each}
    </section>
    {#if platform.info.os !== "android" && platform.info.os !== "ios"}
    <section class="appearance-controls">
      <h3 class="section-title">Games</h3>
      <div class="appearance-row">
        <span title="Applies to emulators and ports that can be told">Game window</span>
        <div class="segmented three" role="radiogroup" aria-label="Game window">
          {#each windowModes as w (w.id)}
            <button role="radio" title={w.hint} aria-checked={windowMode === w.id} class:on={windowMode === w.id} onclick={() => setWindowMode(w.id)}>{w.label}</button>
          {/each}
        </div>
      </div>
    </section>
    {/if}
    <section class="orders">
      <h3 class="section-title">Covers</h3>
      <SourceOrder kind="artwork" label="Asked in this order" names={addonNames} />
    </section>
    {:else if page === "saves"}
    <section class="appearance-controls">
      <label class="appearance-row">
        <span title="Each save file keeps its own; older ones are deleted from this device only">Backups per save</span>
        <input class="field num" type="number" min="1" max="50" step="1" value={backupsPerSave} aria-label="Backups per save"
          onchange={(e) => setBackups(Math.min(50, Math.max(1, Math.round(Number(e.currentTarget.value) || 5))))} />
      </label>
    </section>
    <section class="appearance-controls">
      <div class="appearance-row wide-control">
        <span title="For a save from another emulator that the one starting can't read as it is">Convert saves</span>
        <div class="segmented" role="radiogroup" aria-label="When a save needs converting">
          {#each conversions as c (c.id)}
            <button role="radio" title={c.hint} aria-checked={saveConversion === c.id} class:on={saveConversion === c.id} onclick={() => setConversion(c.id)}>{c.label}</button>
          {/each}
        </div>
      </div>
    </section>
    {:else if page === "library"}
    <section class="appearance-controls">
      <div class="appearance-row wide-control">
        <span title={libraryGroups.find((g) => g.id === prefs.libraryGroup)?.hint}>Group games by</span>
        <div class="segmented five" role="radiogroup" aria-label="Group games by">
          {#each libraryGroups as g (g.id)}
            <button role="radio" title={g.hint} aria-checked={prefs.libraryGroup === g.id} class:on={prefs.libraryGroup === g.id} onclick={() => set("libraryGroup", g.id)}>{g.label}</button>
          {/each}
        </div>
      </div>
    </section>
    <section>
      <h3 class="section-title">Storage</h3>
      <StorageUsage />
      <FolderList
        canPick={setup.can_pick_folder}
        places={setup.source === "romm" ? ["roms", "saves", "bios", "recomps", "emulators"] : ["saves", "bios", "recomps", "emulators"]}
      />
      <div class="row cache-row">
        <span>Cover cache<span class="muted sub">Covers you picked yourself stay</span></span>
        <button class="btn small-btn" aria-label="Clear cover cache" onclick={clearArtworkCache} disabled={clearingArtwork}>Clear</button>
      </div>
      {#if artworkCacheNote}<p class="muted small" role="status">{artworkCacheNote}</p>{/if}
    </section>
    <section class="orders">
      <h3 class="section-title">Where things come from</h3>
      <SourceOrder kind="roms" label="Games" names={addonNames} />
      <SourceOrder kind="bios" label="BIOS" names={addonNames} />
    </section>
    {:else if page === "store"}
    <section class="orders">
      <h3 class="section-title">Where ports and emulators come from</h3>
      <SourceOrder kind="ports" label="Ports" names={addonNames} />
      <SourceOrder kind="emulators" label="Emulators" names={addonNames} />
    </section>
    <section>
      <h3 class="section-title">Store sections</h3>
      {#each prefs.storeSections as section, index (section.id)}
        <div class="store-section">
          <button class="toggle" role="switch" aria-checked={section.on} onclick={() => toggleStoreSection(index)}>
            <span>{storeSectionInfo[section.id].label}<span class="muted sub">{storeSectionInfo[section.id].hint}</span></span>
            <span class="knob" class:on={section.on}></span>
          </button>
          <div class="reorder">
            <button class="btn ghost" onclick={() => moveStoreSection(index, -1)} disabled={index === 0} aria-label="Move {storeSectionInfo[section.id].label} up" title="Move up">↑</button>
            <button class="btn ghost" onclick={() => moveStoreSection(index, 1)} disabled={index === prefs.storeSections.length - 1} aria-label="Move {storeSectionInfo[section.id].label} down" title="Move down">↓</button>
          </div>
        </div>
      {/each}
    </section>
    <section>
      <h3 class="section-title">Updates</h3>
      <button class="toggle" role="switch" aria-checked={prereleases} onclick={togglePrereleases}>
        <span>Offer pre-releases as updates<span class="muted sub">For ports and emulators on stable releases. One you installed as a pre-release or nightly keeps to that channel either way</span></span>
        <span class="knob" class:on={prereleases}></span>
      </button>
    </section>
    {:else if page === "addons"}
    <section>
      <h3 class="section-title">Your Addons
        <button class="title-add" aria-label="Add" aria-expanded={adding} onclick={() => { adding = !adding; addonPreview = null; }}><span class="plus" aria-hidden="true">+</span><span class="label">Add</span></button>
      </h3>
      {#if adding}
        <div class="row compact-row">
          <input class="field" placeholder="owner/repo or addon.json link" aria-label="Addon address" bind:value={addonFrom} onkeydown={(e) => e.key === "Enter" && addonFrom.trim() && previewAddon()} />
          <button class="btn small-btn" disabled={!addonFrom.trim() || !!addonBusy} onclick={() => previewAddon()}>Check</button>
        </div>
      {/if}
      {#if addonPreview}
        <div class="addon">
          <span><strong>{addonPreview.name}</strong></span>
          <span class="muted sub">Reads {addonPreview.hosts.join(", ") || "nothing online"}</span>
          {#if "Err" in addonPreview.compatible}
            <p class="error small">{addonPreview.compatible.Err}</p>
          {:else}
            <div class="actions">
              <button class="btn primary small-btn" disabled={!!addonBusy} onclick={installAddon}>{addonPreview.replaces ? "Replace" : "Add"}</button>
              <button class="btn ghost small-btn" onclick={() => (addonPreview = null)}>Cancel</button>
            </div>
          {/if}
        </div>
      {/if}
      {#if !addonList}
        <p class="muted small">{addonError || "Loading…"}</p>
      {/if}
      {#if addonError && addonList}<p class="error small">{addonError}</p>{/if}
      <!-- One line each: on or off, its settings, remove. Order lives where it matters
           (covers in Appearance; games, ports, emulators and BIOS in Library). -->
      <ul class="addon-list">
        {#each addonsShown as a (a.id)}
          <li class="addon-line" class:off={!a.enabled}>
            <span class="addon-name" title={a.description}>{a.name}{#if addonIssue(a)}<span class="error issue">&nbsp;· {addonIssue(a)}</span>{/if}</span>
            <span class="line-controls">
            {#if hasSettings(a)}
              <button class="btn ghost icon-btn" disabled={!a.enabled} onclick={() => openPage(`addon:${a.id}`)} aria-label="{a.name} settings" title="Settings">
                <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="3" /><path d="m9 3-.5 2-1.6.9-2-.6-3 5.2 1.5 1.5v2L2 15.5l3 5.2 2-.6 1.6.9.5 2h6l.5-2 1.6-.9 2 .6 3-5.2-1.5-1.5v-2L22 10.5l-3-5.2-2 .6-1.6-.9L15 3z" transform="translate(1 0) scale(.92)" /></svg>
              </button>
            {/if}
            <ConfirmButton label="Remove" ariaLabel="Remove {a.name}" disabled={!!addonBusy} onConfirm={() => addonDo(a.id, () => api.removeAddon(a.id))} />
            <button class="toggle compact" role="switch" aria-checked={a.enabled} aria-label="Use {a.name}" onclick={() => addonDo(a.id, () => api.setAddonEnabled(a.id, !a.enabled))}>
              <span class="knob" class:on={a.enabled}></span>
            </button>
            </span>
          </li>
        {/each}
      </ul>
    </section>
    <section>
      <h3 class="section-title">More Addons</h3>
      {#if directory === null}
        <p class="muted small">{directoryError || "Loading…"}</p>
      {:else}
        <ul class="addon-list">
        {#each directory.filter((d) => !addonList?.some((a) => a.id === d.id)) as d (d.id)}
          <li class="addon-line">
            <span class="addon-name" title={d.problem ?? d.description}>{d.name}{#if d.problem}<span class="error issue"> · Can't add</span>{/if}</span>
            <span class="line-controls">{#if !d.problem}<button class="btn small-btn" disabled={!!addonBusy} onclick={() => addFromDirectory(d.from)}>Add</button>{/if}</span>
          </li>
        {:else}
          <li><span class="muted small">You have every Addon.</span></li>
        {/each}
        </ul>
      {/if}
    </section>
    {:else if pageAddon}
    {@const a = pageAddon}
    <section>
      <p class="muted small addon-status">
        {a.description}
        {#if a.problem}<br /><span class="error">Can't load: {a.problem}</span>
        {:else if a.report.refreshed_at}<br />{a.report.entries ? `${a.report.entries} entries · ` : ""}updated {when(a.report.refreshed_at)}{#if a.report.offline}{" · offline"}{/if}{/if}
        {#if a.report.error}<br /><span class="error">Refresh failed, using its last list</span>{/if}
      </p>
    </section>
    {#if a.sign_in}
    <section>
      <h3 class="section-title">Account</h3>
      <div class="row">
        <span>{a.sign_in.account ? `Signed in as ${a.sign_in.account}` : `Sign in with ${a.sign_in.provider}`}<span class="muted sub">Opens your browser. Romora keeps the sign-in in your system keychain.</span></span>
        {#if a.sign_in.account}<button class="btn ghost small-btn" disabled={!!addonBusy} onclick={() => addonDo(a.id, () => api.addonSignOut(a.id))}>Sign out</button>
        {:else}<button class="btn primary small-btn" disabled={!!addonBusy} onclick={() => addonDo(a.id, () => api.addonSignIn(a.id))}>Sign in</button>{/if}
      </div>
    </section>
    {/if}
    {#each a.fields.filter((f) => f.kind === "folder") as f (f.id)}
    <section>
      <h3 class="section-title">{f.label === "Folder" ? "Folders" : f.label}</h3>
      <ul class="addon-list">
        {#each folders(f.value) as path (path)}
          <li class="addon-line">
            <span class="addon-name" title={path}>{path}</span>
            <span class="line-controls"><ConfirmButton label="Remove" ariaLabel="Remove {path}" disabled={!!addonBusy || folders(f.value).length < 2} onConfirm={() => removeFolder(a, f.id, f.value, path)} /></span>
          </li>
        {:else}
          <li class="addon-line"><span class="muted small">No folder yet</span></li>
        {/each}
      </ul>
      <button class="btn small-btn add-folder" disabled={!!addonBusy || !setup.can_pick_folder} onclick={() => addFolder(a, f.id, f.value)}>+ Add folder</button>
    </section>
    {/each}
    {#if a.fields.some((f) => f.kind !== "folder")}
    <section class="appearance-controls">
      <h3 class="section-title">{a.provides.includes("roms") && a.fields.some((f) => f.kind === "url") ? "Server" : "Settings"}</h3>
      {#each a.fields.filter((f) => f.kind !== "folder") as f (f.id)}
        <label class="appearance-row"><span>{f.label}</span>
          {#if f.kind === "secret"}
            <input class="field" type="password" placeholder={f.set ? "Saved · type to replace" : f.label} aria-label={f.label} onchange={(e) => addonDo(a.id, () => api.setAddonField(a.id, f.id, e.currentTarget.value))} />
          {:else}
            <input class="field" type={f.kind === "url" ? "url" : "text"} value={f.value} placeholder={f.kind === "url" ? "https://" : ""} aria-label={f.label} onchange={(e) => addonDo(a.id, () => api.setAddonField(a.id, f.id, e.currentTarget.value))} />
          {/if}
        </label>
      {/each}
      {#if a.fields.some((f) => f.kind === "url")}
        <!-- Connects with what's typed above and says plainly whether it worked. -->
        <div class="sync-all">
          <button class="btn primary" disabled={checking === a.id} onclick={() => checkAddon(a.id)}>{checking === a.id ? "Connecting…" : "Connect and verify"}</button>
          {#if checkNote[a.id]}<span class="small" class:error={!checkNote[a.id].ok} class:ok-note={checkNote[a.id].ok}>{checkNote[a.id].text}</span>{/if}
        </div>
      {/if}
    </section>
    {/if}
    {#if a.id.startsWith("romm")}
    <section>
      <h3 class="section-title">Saves</h3>
      <button class="toggle" role="switch" aria-checked={saveTarget === "romm"} disabled={!rommAvailable} onclick={() => setTarget(saveTarget === "romm" ? "folder" : "romm")}>
        <span>Sync saves automatically</span>
        <span class="knob" class:on={saveTarget === "romm"}></span>
      </button>
    </section>
    {/if}
    {#if a.homepage || addonError}
    <section>
      {#if a.homepage}<button class="btn ghost small-btn" onclick={() => openUrl(a.homepage!)}>Website</button>{/if}
      {#if addonError}<p class="error small">{addonError}</p>{/if}
    </section>
    {/if}
    {:else if page === "sync"}
    <section>
      <h3 class="section-title">GitHub</h3>
      <GithubAccount />
      {#if github.login}
        <div class="appearance-row">
          <span>What to sync</span>
          <div class="segmented two" role="radiogroup" aria-label="What to sync">
            <button role="radio" aria-checked={sync.enabled} class:on={sync.enabled} onclick={() => setSyncEnabled(true)}>Everything</button>
            <button role="radio" aria-checked={!sync.enabled} class:on={!sync.enabled} onclick={() => setSyncEnabled(false)}>Nothing</button>
          </div>
        </div>
      {/if}
      <SyncSettings />
    </section>
    {:else if page === "achievements"}
    <section>
      <h3 class="section-title">RetroAchievements</h3>
      <RetroAchievementsAccount />
      <button class="toggle" role="switch" aria-checked={prefs.raSignedOutNote} onclick={() => set("raSignedOutNote", !prefs.raSignedOutNote)}>
        <span>Say when you're not signed in<span class="muted sub">Game info shows a short note instead of hiding achievements</span></span>
        <span class="knob" class:on={prefs.raSignedOutNote}></span>
      </button>
    </section>
    {:else if page === "about"}
    <section>
      <div class="about">
        <Logo full class="about-logo" />
        <p class="muted">A lightweight, controller-first launcher for your games, PC ports and emulators.</p>
      </div>
      <div class="row"><span>Version</span><span class="muted">{version}</span></div>
      <div class="row"><span>License</span><span class="muted">MIT</span></div>
      <div class="row">
        <span>Console pictures</span>
        <button class="linkish muted" onclick={() => openLink(ICON_CREDIT.url)}>{ICON_CREDIT.name} · {ICON_CREDIT.license}</button>
      </div>
      <div class="links">
        <button class="btn" onclick={() => openLink("https://github.com/ensapra/romora")}>Source on GitHub</button>
        <button class="btn ghost" onclick={() => openLink("https://github.com/ensapra/romora/releases")}>Release notes</button>
      </div>
    </section>
    {:else if page === "downloads"}
    <section>
      <h3 class="section-title">Romora</h3>
    <div class="row">
      <span class="muted small">
        {#if updates.status === "checking"}Checking…
        {:else if updates.status === "downloading"}Downloading {updates.available}… {Math.round(updates.progress * 100)}%
        {:else if updates.status === "ready"}{updates.available} is ready. {platform.info.capabilities.app_updates === "apk" ? "Install" : "Restart"} to finish.
        {:else if updates.status === "error"}{updates.available ? "Couldn't update" : "Couldn't check"}: {updates.error}
        {:else if updates.available}{updates.available} is available
        {:else if updates.lastChecked}Up to date
        {:else}Not checked yet{/if}
      </span>
      {#if updates.status === "ready"}
        <button class="btn primary small-btn" onclick={restart}>{platform.info.capabilities.app_updates === "apk" ? "Install" : "Restart now"}</button>
      {:else if updates.available && updates.status !== "downloading"}
        <button class="btn primary small-btn" onclick={() => download()}>Update</button>
      {:else}
        <button class="btn small-btn" onclick={checkNow} disabled={!inApp || updates.status === "checking"}>Check for updates</button>
      {/if}
    </div>
    <button class="toggle" role="switch" aria-checked={prefs.autoCheck} onclick={() => set("autoCheck", !prefs.autoCheck)}>
      <span>Check for updates automatically</span><span class="knob" class:on={prefs.autoCheck}></span>
    </button>
      {#if platform.info.capabilities.app_updates !== "unavailable"}
      <button class="toggle" role="switch" aria-checked={prefs.autoInstall} onclick={() => set("autoInstall", !prefs.autoInstall)}>
        <span>Download updates automatically<span class="muted sub">{platform.info.capabilities.app_updates === "apk" ? "Then tap Install; Android asks you to confirm" : "Installed the next time you restart Romora"}</span></span>
        <span class="knob" class:on={prefs.autoInstall}></span>
      </button>
      {:else}
        <p class="muted small">App updates are unavailable on this device.</p>
    {/if}

    </section>
    <section>
      <h3 class="section-title">Ports and emulators</h3>
      <button class="toggle" role="switch" aria-checked={prefs.autoUpdateApps} onclick={() => set("autoUpdateApps", !prefs.autoUpdateApps)}>
        <span>Update automatically<span class="muted sub">New releases download in the background; a game that's open keeps its version until it closes</span></span>
        <span class="knob" class:on={prefs.autoUpdateApps}></span>
      </button>
    </section>
    <section class="appearance-controls">
      <h3 class="section-title">Downloads</h3>
      <label class="appearance-row">
        <span>At the same time</span>
        <input class="field num" type="number" min="1" max="8" step="1" value={prefs.maxDownloads} aria-label="Downloads at the same time"
          onchange={(e) => set("maxDownloads", Math.min(8, Math.max(1, Math.round(Number(e.currentTarget.value) || 1))))} />
      </label>
      <label class="appearance-row">
        <span>Max speed <span class="muted">MB/s</span></span>
        <input class="field num" type="number" min="0" step="1" value={prefs.maxSpeed || ""} placeholder="No limit" aria-label="Max download speed in MB/s"
          onchange={(e) => set("maxSpeed", Math.max(0, Math.round(Number(e.currentTarget.value) || 0)))} />
      </label>
    </section>
    {:else if page === "report"}
    <BugReport />
    {/if}
    </div>
    {/key}
  </div>
</div>


<HintBar hints={[{ action: "confirm", label: "Select" }, { action: "back", label: "Close" }]} />

<style>
  /* Every setting is one card row: label on the left, its control on the right, the same
     height and the same small gap everywhere. */
  .appearance-controls { gap: 6px; }
  /* One line per setting, phones included: the label, then its control. */
  .appearance-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) var(--control-w);
    align-items: center;
    gap: 12px;
    min-height: 48px;
    padding: 5px 5px 5px 14px;
    background: var(--surface);
    border-radius: 10px;
  }
  /* Every control in Settings is the same width, so they line up from page to page. */
  .pane { --control-w: min(360px, 60%); }
  .appearance-row .segmented { background: transparent; padding: 0; }
  .appearance-row .segmented button { padding-block: 7px; }
  .appearance-row .slider { padding-right: 10px; }
  .appearance-row .field { width: 100%; padding-block: 7px; background: var(--bg); }
  .appearance-row > span, .appearance-row > label { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .segmented.four { grid-template-columns: repeat(4, minmax(0, 1fr)); }
  .narrow { display: none; }
  .appearance-row .slider { width: 100%; margin: 0; }
  .appearance-row .segmented { margin: 0; }

  .settings {
    z-index: 11;
    position: fixed;
    /* Fixed, so the body's safe-area padding doesn't apply: keep clear of the status bar,
       notches and the gesture bar here too. */
    inset: calc(var(--titlebar, 0px) + var(--safe-top)) var(--safe-right) 0 var(--safe-left);
    background: var(--bg);
    display: grid;
    grid-template-columns: 230px minmax(0, 1fr);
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
  .phone-only {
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
    border-radius: 10px;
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
    font-size: 0.8rem;
  }
  .content {
    overflow-y: auto;
    padding: 22px 32px 60px;
  }
  .content header {
    max-width: 640px;
    margin-bottom: 18px;
  }
  .pane {
    max-width: 640px;
    display: flex;
    flex-direction: column;
    gap: 22px;
  }
  .about {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-bottom: 6px;
  }
  .about :global(.about-logo) {
    height: 30px;
    align-self: flex-start;
  }
  .about p {
    margin: 0;
  }
  .links {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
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
      border-radius: 12px;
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
      font-size: 1.3rem;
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
    .back {
      min-width: 44px;
      min-height: 44px;
      padding: 0;
      justify-content: center;
      font-size: 1.6rem;
      line-height: 1;
    }
    .pane {
      gap: 22px;
    }
    /* Phones: the same card rows, the control taking a fixed share so they line up. */
    .pane { --control-w: 62%; }
    .appearance-row { gap: 8px; }
    .appearance-row > span, .appearance-row > label { font-size: 0.92rem; }
    .segmented.four { grid-template-columns: repeat(4, minmax(0, 1fr)) !important; }
    .wide { display: none; }
    .narrow { display: inline; }
    .appearance-row .segmented button {
      padding-inline: 2px;
      font-size: 0.8rem;
    }
    .segmented button {
      min-height: 40px;
    }
    .row {
      flex-wrap: wrap;
      align-items: center;
    }
    .toggle {
      min-height: 52px;
      gap: 12px;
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
    font-size: 1.3rem;
  }
  h3 {
    margin: 0 0 6px;
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 14px;
    background: var(--surface);
    border-radius: 10px;
  }
  .segmented {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 4px;
    padding: 4px;
    background: var(--surface);
    border-radius: 12px;
  }
  .segmented button {
    border: 0;
    background: transparent;
    border-radius: 9px;
    padding: 7px 4px;
    font-size: 0.88rem;
    font-weight: 600;
    color: var(--muted);
  }
  .cache-row {
    align-items: center;
  }
  .small-btn {
    padding: 6px 12px;
    font-size: 0.85rem;
  }
  .sub {
    display: block;
    font-size: 0.78rem;
    font-weight: 400;
  }
  .segmented.two {
    grid-template-columns: repeat(2, 1fr);
  }
  .addon { display: flex; flex-direction: column; gap: 6px; padding: 12px; background: var(--surface); border-radius: 10px; margin-bottom: 8px; }
  /* Addons are card rows like every other setting: name left, its controls right in the
     shared control width. */
  .addon-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .addon-list li { display: grid; grid-template-columns: minmax(0, 1fr) var(--control-w); align-items: center; gap: 12px; padding: 5px 5px 5px 14px; min-height: 48px; background: var(--surface); border-radius: 10px; }
  .line-controls { display: flex; align-items: center; justify-content: flex-end; gap: 6px; }
  .addon-list .toggle.compact { background: none; padding: 0 9px 0 4px; min-height: 0; }
  .addon-list .toggle:not(.compact) { background: none; padding: 0; min-height: 0; }
  .addon-name { font-weight: 400; }
  .compact-row { padding: 6px 6px 6px 12px; align-items: center; }
  .compact-row .field { flex: 1; min-width: 0; }
  .addon .actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .toggle.compact { width: auto; }
  /* Buttons in a card row stay small so every row is the same height as a switch row. */
  .line-controls :global(.btn) { padding: 5px 10px; min-height: 0; font-size: 0.88rem; }
  .addon-list li { padding-block: 0; }
  .error { color: var(--danger, #e5484d); }
  .reorder { display: flex; gap: 4px; margin-left: auto; }
  /* The toggle and its arrows share one card. */
  .store-section { display: flex; align-items: center; gap: 4px; background: var(--surface); border-radius: 10px; padding-right: 6px; }
  .store-section .toggle { flex: 1; min-width: 0; background: transparent; }
  .reorder .btn { min-width: 36px; padding: 5px; }
  .slider {
    width: 100%;
    accent-color: var(--accent);
    margin: 0 0 6px;
  }
  .addon-line .addon-name { min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .addon-line.off .addon-name { color: var(--muted); }
  .addon-line .issue { font-size: 0.85rem; }
  .icon-btn { padding: 6px; display: grid; place-items: center; }
  .icon-btn svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linejoin: round; }
  .add-folder { margin-top: 8px; align-self: flex-start; }
  .orders { display: flex; flex-direction: column; gap: 14px; }
  .addon-status { line-height: 1.5; }
  .ok-note { color: var(--accent); }
  .field.num { width: 100%; }
  .sync-all {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
    margin-top: 12px;
  }
  .segmented.three {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  .segmented.five {
    grid-template-columns: repeat(5, minmax(0, 1fr));
  }
  @media (max-width: 600px) {
    .segmented.five {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
    /* Four choices don't fit one phone row with readable labels: two by two. */
    .segmented:not(.two):not(.three):not(.five) {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .segmented button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
  }
  .toggle {
    display: flex;
    justify-content: space-between;
    align-items: center;
    width: 100%;
    min-height: 48px;
    border: 0;
    background: var(--surface);
    border-radius: 10px;
    padding: 8px 14px;
    text-align: left;
  }
  .knob {
    width: 38px;
    height: 22px;
    border-radius: 11px;
    background: var(--surface-2);
    position: relative;
    transition: background 0.15s;
    flex: none;
  }
  .knob::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--muted);
    transition: transform 0.15s, background 0.15s;
  }
  .knob.on {
    background: var(--accent);
  }
  .knob.on::after {
    transform: translateX(16px);
    background: var(--accent-ink);
  }
  .segmented button.on {
    background: var(--surface-2);
    color: var(--text);
  }
  .small {
    font-size: 0.88rem;
    margin: 4px 0 0;
  }
  @keyframes slide {
    from {
      transform: translateX(30px);
      opacity: 0;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  .linkish {
    border: 0;
    background: none;
    padding: 0;
    text-decoration: underline;
    text-underline-offset: 3px;
  }
</style>
