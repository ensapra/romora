<script lang="ts">
  import StorageUsage from "./StorageUsage.svelte";
  import { onMount } from "svelte";
  import { fly } from "svelte/transition";
  import Logo from "./Logo.svelte";
  import { api, onCatalogChanged, type AddonKind, type AddonListing, type AddonPreview, type AddonView, type ArtworkSettings, type BiosSource, type ConflictPolicy, type SaveTarget, type SetupState, type WindowMode } from "./api";
  import { artworkChanged } from "./artwork.svelte";
  import { focusFirst, onAction, pad } from "./gamepad.svelte";
  import { prefs, savePrefs, storeSectionInfo, type ButtonLayout, type Theme, type HomeArtShape, type ArtFit } from "./prefs.svelte";
  import Glyph from "./Glyph.svelte";
  import GithubAccount from "./GithubAccount.svelte";
  import RetroAchievementsAccount from "./RetroAchievementsAccount.svelte";
  import SyncSettings from "./SyncSettings.svelte";
  import HintBar from "./HintBar.svelte";
  import FolderList from "./FolderList.svelte";
  import BugReport from "./BugReport.svelte";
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
  let openAddon = $state<string | null>(null);
  const shownAddon = $derived(addonList?.find((a) => a.id === openAddon) ?? null);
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
      openAddon = v.id;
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
      if (v.sign_in || v.fields.length) openAddon = v.id;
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
    if (setup.saves_sync_supported) api.syncSettings().then((s) => (policy = s.conflict_policy)).catch(() => {});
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

  const pages = $derived(
    [
      { id: "appearance", label: "Appearance", group: "Working" },
      { id: "controller", label: "Controller", group: "Working" },
      { id: "artwork", label: "Artwork", group: "Working" },
      { id: "saves", label: "Saves", group: "Experimental" },
      { id: "library", label: "Library", group: "Working" },
      { id: "store", label: "Store", group: "Working" },
      { id: "addons", label: "Addons", group: "Working" },
      { id: "github", label: "GitHub" },
      { id: "achievements", label: "Achievements" },
      { id: "updates", label: "Updates" },
      { id: "about", label: "About" },
      { id: "report", label: "Report a bug" },
    ].map((p) => ({ group: p.group ?? "Experimental", ...p })),
  );
  let page = $state("appearance");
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
      {#each ["Working", "Experimental"] as group}
        <div class="group" role="group" aria-label={group}>
          <h3 class="group-label">{group}</h3>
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
      <h2>{pages.find((p) => p.id === page)?.label}</h2>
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
        <span>If artwork doesn't fit</span>
        <div class="segmented three" role="radiogroup" aria-label="If artwork doesn't fit">
          {#each [{ id: "crop", label: "Crop", hint: "Fill the card, trimming the edges" }, { id: "frame", label: "Keep layout", hint: "Same card shape, with bars around the art" }, { id: "adapt", label: "Adapt", hint: "The card follows the art's own shape" }] as fit}
            <button role="radio" title={fit.hint} aria-checked={prefs.artFit === fit.id} class:on={prefs.artFit === fit.id} onclick={() => set("artFit", fit.id as ArtFit)}>{fit.label}</button>
          {/each}
        </div>
      </div>
      <div class="appearance-row">
        <label for="games-per-row">Games per row · {prefs.perRow}</label>
        <input id="games-per-row" class="slider" type="range" min="2" max="10" step="1" aria-label="Games per row" value={prefs.perRow} oninput={(e) => set("perRow", Number(e.currentTarget.value))} />
      </div>
      {#each homeOptions as option (option.key)}
        <RevealModeControl label={option.label} value={prefs[option.key]} onchange={(value) => set(option.key, value)} />
      {/each}
    </section>
    {:else if page === "controller"}
    <section>
      <h3 class="section-title">Controller</h3>
    <div class="row">
      <span>Connected</span>
      <span class="muted name">{pad.name || "None detected"}</span>
    </div>
    <p class="muted small">Button icons</p>
    <div class="segmented" role="radiogroup" aria-label="Button icons">
      {#each layouts as l (l.id)}
        <button role="radio" aria-checked={prefs.buttonLayout === l.id} class:on={prefs.buttonLayout === l.id} onclick={() => setLayout(l.id)}>
          {l.label}
        </button>
      {/each}
    </div>
    <div class="preview-glyphs">
      <span><Glyph action="confirm" /> Select</span>
      <span><Glyph action="back" /> Back</span>
      <span><Glyph action="options" /> Info</span>
      <span><Glyph action="menu" /> Settings</span>
    </div>

    </section>
    {:else if page === "artwork"}
    <section>
      <h3 class="section-title">Cover sources</h3>
      <button class="row link-row" onclick={() => openPage("addons")}><span>Covers come from your Addons<span class="muted sub">Your folders, RomM and libretro thumbnails, in Addon order.</span></span><span aria-hidden="true">›</span></button>
      {#if artworkError}<p class="error">Couldn't save artwork settings: {artworkError}</p>{/if}
      <div class="row cache-row">
        <span>Artwork cache<span class="muted sub">Downloaded covers are fetched again with these settings. Covers you picked yourself stay.</span></span>
        <button class="btn small-btn" onclick={clearArtworkCache} disabled={clearingArtwork}>Clear artwork cache</button>
      </div>
      {#if artworkCacheNote}<p class="muted small" role="status">{artworkCacheNote}</p>{/if}
    </section>
    {:else if page === "saves"}
    <section>
      <h3 class="section-title">Saves</h3>
      {#if rommAvailable}
        <div class="segmented two" role="radiogroup" aria-label="Where saves go">
          <button role="radio" aria-checked={saveTarget === "romm"} class:on={saveTarget === "romm"} onclick={() => setTarget("romm")}>Sync with RomM</button>
          <button role="radio" aria-checked={saveTarget === "folder"} class:on={saveTarget === "folder"} onclick={() => setTarget("folder")}>Only this device</button>
        </div>
      {:else}
        <div class="segmented two" role="radiogroup" aria-label="Where saves go">
          <button role="radio" aria-checked={true} class="on" disabled>Only this device</button>
          <button role="radio" aria-checked={false} disabled title={setup.saves_sync_disabled_reason ?? "Save sync is unavailable for this source combination."}>Sync with RomM · unavailable</button>
        </div>
        <p class="muted small">{setup.saves_sync_disabled_reason || "Saves stay on this device for this source combination."}</p>
      {/if}
      {#if rommAvailable && saveTarget === "romm"}
        <p class="muted small">Saves sync with RomM when a game closes. When a save changed on both sides:</p>
        <div class="segmented" role="radiogroup" aria-label="When a save changed on both sides">
          {#each policies as p (p.id)}
            <button role="radio" aria-checked={policy === p.id} class:on={policy === p.id} onclick={() => setPolicy(p.id)}>{p.label}</button>
          {/each}
        </div>
        <p class="muted small">{policies.find((p) => p.id === policy)?.hint} A backup is kept before any save is replaced.</p>
      {/if}
    </section>
    {:else if page === "library"}
    <section>
      <h3 class="section-title">Group games by</h3>
      <div class="segmented five" role="radiogroup" aria-label="Group games by">
        {#each libraryGroups as g (g.id)}
          <button role="radio" title={g.hint} aria-checked={prefs.libraryGroup === g.id} class:on={prefs.libraryGroup === g.id} onclick={() => set("libraryGroup", g.id)}>{g.label}</button>
        {/each}
      </div>
      <p class="muted small">{libraryGroups.find((g) => g.id === prefs.libraryGroup)?.hint}</p>
    </section>
    <section>
      <h3 class="section-title">Game sources</h3>
      <button class="row link-row" onclick={() => openPage("addons")}><span>RomM servers and folders are Addons now<span class="muted sub">Add, sign in and choose what each gives in Addons.</span></span><span aria-hidden="true">›</span></button>
    </section>

    {#if platform.info.os !== "android" && platform.info.os !== "ios"}
      <section>
        <h3 class="section-title">Game window</h3>
        <div class="segmented three" role="radiogroup" aria-label="Game window">
          {#each windowModes as w (w.id)}
            <button role="radio" aria-checked={windowMode === w.id} class:on={windowMode === w.id} onclick={() => setWindowMode(w.id)}>
              {w.label}
            </button>
          {/each}
        </div>
        <p class="muted small">
          {windowModes.find((w) => w.id === windowMode)?.hint} Applies to emulators and ports that can be told; the rest open as they
          always do.
        </p>
      </section>
    {/if}
    <section>
      <h3 class="section-title">BIOS</h3>
      {#if setup.can_pick_folder}
        <div class="segmented two" role="radiogroup" aria-label="Where BIOS files come from">
          <button role="radio" aria-checked={biosSource === "romm"} class:on={biosSource === "romm"} onclick={() => setBiosSource("romm")}>
            From RomM
          </button>
          <button role="radio" aria-checked={biosSource === "folder"} class:on={biosSource === "folder"} onclick={() => setBiosSource("folder")}>
            Only my folder
          </button>
        </div>
        <p class="muted small">
          {biosSource === "romm"
            ? biosRomm
              ? "When a game needs a BIOS that isn't in the BIOS folder, Romora gets it from your RomM server's firmware."
              : "Sign in to a RomM server (Saves above, or Switch library) so Romora can fetch BIOS files from it."
            : "Romora only uses the BIOS folder, one folder per console. It tells you when one is missing."}
        </p>
      {:else}
        <p class="muted small">On phones, each emulator app keeps its own BIOS files.</p>
      {/if}
    </section>
    <section>
      <h3 class="section-title">Storage</h3>
      <StorageUsage />
      <FolderList
        canPick={setup.can_pick_folder}
        places={setup.source === "romm" ? ["roms", "saves", "bios", "recomps", "emulators"] : ["saves", "bios", "recomps", "emulators"]}
      />
    </section>
    {:else if page === "store"}
    <section>
      <h3 class="section-title">Updates</h3>
      <button class="toggle" role="switch" aria-checked={prereleases} onclick={togglePrereleases}>
        <span>Offer pre-releases as updates<span class="muted sub">For ports and emulators on stable releases. One you installed as a pre-release or nightly keeps to that channel either way</span></span>
        <span class="knob" class:on={prereleases}></span>
      </button>
    </section>
    <section>
      <h3 class="section-title">Store sections</h3>
      <p class="muted small">Choose what the Store shows and in which order.</p>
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
    {:else if page === "addons"}
    {#if shownAddon}
    {@const a = shownAddon}
    <section>
      <button class="btn ghost small-btn back-link" onclick={() => (openAddon = null)}>‹ Addons</button>
      <div class="addon-head">
        <span>
          <strong class="addon-title">{a.name}</strong> <span class="muted small">{a.version}</span>
          <span class="muted sub">{a.description}</span>
          <span class="muted sub">
            {#if a.problem}Can't load: {a.problem}
            {:else if a.report.refreshed_at}{a.report.entries ? `${a.report.entries} entries · ` : ""}updated {when(a.report.refreshed_at)}{#if a.report.offline}{" · offline"}{/if}
            {:else}Not set up yet{/if}
          </span>
          {#if a.report.error}<span class="error sub">Refresh failed, using its last list</span>{/if}
          {#if a.update_error}<span class="error sub">{a.update_error}</span>{/if}
        </span>
        <button class="toggle compact" role="switch" aria-checked={a.enabled} aria-label="Use {a.name}" onclick={() => addonDo(a.id, () => api.setAddonEnabled(a.id, !a.enabled))}>
          <span class="knob" class:on={a.enabled}></span>
        </button>
      </div>
    </section>
    <section>
      <h3 class="section-title">Gives</h3>
      {#each a.provides as k (k)}
        <button class="toggle" role="switch" aria-checked={a.kinds_on.includes(k)} disabled={!a.enabled} onclick={() => addonDo(a.id, () => api.setAddonKind(a.id, k, !a.kinds_on.includes(k)))}>
          <span>{kindLabels[k]}{#if k === "saves"}<span class="muted sub">Saves sync to one place only</span>{/if}</span>
          <span class="knob" class:on={a.kinds_on.includes(k)}></span>
        </button>
      {/each}
    </section>
    {#if a.fields.length || a.sign_in}
    <section>
      <h3 class="section-title">Account</h3>
      {#if a.sign_in}
        <div class="row">
          <span>{a.sign_in.account ? `Signed in as ${a.sign_in.account}` : `Sign in with ${a.sign_in.provider}`}<span class="muted sub">Opens your browser. Romora keeps the sign-in in your system keychain.</span></span>
          {#if a.sign_in.account}<button class="btn ghost small-btn" disabled={!!addonBusy} onclick={() => addonDo(a.id, () => api.addonSignOut(a.id))}>Sign out</button>
          {:else}<button class="btn primary small-btn" disabled={!!addonBusy} onclick={() => addonDo(a.id, () => api.addonSignIn(a.id))}>Sign in</button>{/if}
        </div>
      {/if}
      {#each a.fields as f (f.id)}
        <label class="field-label">{f.label}
          {#if f.kind === "folder"}
            <div class="row compact-row">
              <span class="name">{f.value || "No folder yet"}</span>
              <button class="btn ghost small-btn" onclick={async () => { const path = await pickFolder(); if (path) addonDo(a.id, () => api.setAddonField(a.id, f.id, path)); }}>Change</button>
            </div>
          {:else if f.kind === "secret"}
            <input class="field" type="password" placeholder={f.set ? "Saved · type to replace" : f.label} aria-label={f.label} onchange={(e) => addonDo(a.id, () => api.setAddonField(a.id, f.id, e.currentTarget.value))} />
          {:else}
            <input class="field" type={f.kind === "url" ? "url" : "text"} value={f.value} placeholder={f.kind === "url" ? "https://" : ""} aria-label={f.label} onchange={(e) => addonDo(a.id, () => api.setAddonField(a.id, f.id, e.currentTarget.value))} />
          {/if}
        </label>
      {/each}
    </section>
    {/if}
    <section>
      <div class="actions">
        {#if a.rollback}<button class="btn ghost small-btn" disabled={!!addonBusy} onclick={() => addonDo(a.id, () => api.rollbackAddon(a.id))}>Back to {a.rollback}</button>{/if}
        {#if a.homepage}<button class="btn ghost small-btn" onclick={() => openUrl(a.homepage!)}>Website</button>{/if}
        <ConfirmButton label="Remove" ariaLabel="Remove {a.name}" disabled={!!addonBusy} onConfirm={async () => { const id = a.id; openAddon = null; await addonDo(id, () => api.removeAddon(id)); }} />
      </div>
      {#if addonError}<p class="error small">{addonError}</p>{/if}
    </section>
    {:else}
    <section>
      <h3 class="section-title">Addons
        <button class="title-add" aria-label="Add" aria-expanded={adding} onclick={() => { adding = !adding; addingAddress = false; addonPreview = null; }}>+</button>
      </h3>
      {#if adding}
        <div class="actions">
          <button class="btn small-btn" disabled={!!addonBusy} onclick={() => addBuiltin("romm")}>RomM server</button>
          {#if setup.can_pick_folder}<button class="btn small-btn" disabled={!!addonBusy} onclick={() => addBuiltin("folder")}>Folder</button>{/if}
          <button class="btn ghost small-btn" class:on={addingAddress} onclick={() => (addingAddress = !addingAddress)}>Addon by address</button>
        </div>
        {#if addingAddress}
          <div class="row compact-row">
            <input class="field" placeholder="owner/repo or addon.json link" aria-label="Addon address" bind:value={addonFrom} onkeydown={(e) => e.key === "Enter" && addonFrom.trim() && previewAddon()} />
            <button class="btn small-btn" disabled={!addonFrom.trim() || !!addonBusy} onclick={() => previewAddon()}>Check</button>
          </div>
        {/if}
      {/if}
      {#if addonPreview}
        <div class="addon">
          <span><strong>{addonPreview.name}</strong> <span class="muted small">{addonPreview.version}</span></span>
          <span class="muted sub">Reads {addonPreview.hosts.join(", ") || "nothing online"}</span>
          {#if "Err" in addonPreview.compatible}
            <p class="error small">{addonPreview.compatible.Err}</p>
          {:else}
            <div class="actions">
              <button class="btn primary small-btn" disabled={!!addonBusy} onclick={installAddon}>{addonPreview.replaces ? `Replace ${addonPreview.replaces}` : "Add"}</button>
              <button class="btn ghost small-btn" onclick={() => (addonPreview = null)}>Cancel</button>
            </div>
          {/if}
        </div>
      {/if}
      <p class="muted small">Games, saves, covers, ports and emulators all come from here. Higher wins when two give the same thing.</p>
      {#if !addonList}
        <p class="muted small">{addonError || "Loading…"}</p>
      {:else}
        {#each addonList as a, index (a.id)}
          <div class="addon" class:off={!a.enabled}>
            <div class="addon-head">
              <button class="addon-open" onclick={() => (openAddon = a.id)} aria-label="Open {a.name}">
                <strong>{a.name}</strong>
                <span class="kinds">{#each a.provides as k (k)}<span class="kind" class:off={!a.kinds_on.includes(k)}>{kindLabels[k]}</span>{/each}</span>
                <span class="muted sub">
                  {#if a.problem}Can't load: {a.problem}
                  {:else if a.report.error}<span class="error">Refresh failed, using its last list</span>
                  {:else if a.update_error}<span class="error">{a.update_error}</span>
                  {:else if a.sign_in && !a.sign_in.account}Not signed in
                  {:else if a.fields.some((f) => f.required && !f.value && !f.set)}Needs setting up
                  {:else if a.report.refreshed_at}{a.report.entries ? `${a.report.entries} entries · ` : ""}{when(a.report.refreshed_at)}{/if}
                </span>
              </button>
              <button class="toggle compact" role="switch" aria-checked={a.enabled} aria-label="Use {a.name}" onclick={() => addonDo(a.id, () => api.setAddonEnabled(a.id, !a.enabled))}>
                <span class="knob" class:on={a.enabled}></span>
              </button>
            </div>
            <div class="actions">
              <button class="btn ghost small-btn" onclick={() => addonDo(a.id, () => api.moveAddon(a.id, true))} disabled={index === 0} aria-label="Move {a.name} up" title="Move up">↑</button>
              <button class="btn ghost small-btn" onclick={() => addonDo(a.id, () => api.moveAddon(a.id, false))} disabled={index === addonList.length - 1} aria-label="Move {a.name} down" title="Move down">↓</button>
            </div>
          </div>
        {/each}
        <div class="actions">
          <button class="btn small-btn" disabled={!!addonBusy} onclick={() => addonDo("refresh", api.refreshAddons)}>{addonBusy === "refresh" ? "Refreshing…" : "Refresh all"}</button>
        </div>
      {/if}
      {#if addonError && addonList}<p class="error small">{addonError}</p>{/if}
    </section>
    <section>
      <h3 class="section-title">More Addons</h3>
      {#if directory === null}
        <p class="muted small">{directoryError || "Loading…"}</p>
      {:else}
        {#each directory.filter((d) => !addonList?.some((a) => a.id === d.id)) as d (d.id)}
          <div class="addon">
            <div class="addon-head">
              <span>
                <strong>{d.name}</strong> <span class="muted small">{d.version}{d.lists ? "" : " · setup only"}</span>
                <span class="kinds">{#each d.provides as k (k)}<span class="kind">{kindLabels[k]}</span>{/each}</span>
                <span class="muted sub clamp">{d.description}</span>
                {#if d.problem}<span class="error sub">{d.problem}</span>{/if}
              </span>
              {#if !d.problem}<button class="btn small-btn" disabled={!!addonBusy} onclick={() => addFromDirectory(d.from)}>Add</button>{/if}
            </div>
          </div>
        {:else}
          <p class="muted small">You have every Addon.</p>
        {/each}
      {/if}
    </section>
    {/if}
    {:else if page === "github"}
    <section>
      <h3 class="section-title">GitHub</h3>
    <GithubAccount />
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
    {:else if page === "updates"}
    <section>
      <h3 class="section-title">Updates</h3>
    <div class="row">
      <span>Installed version</span>
      <span class="muted">{version}</span>
    </div>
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
        <button class="btn ghost" onclick={() => openPage("report")}>Report a bug</button>
      </div>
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
  .appearance-controls { gap: 10px; }
  .appearance-row { display: grid; grid-template-columns: minmax(100px, 1fr) minmax(0, 260px); align-items: center; gap: 12px; }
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
  .group-label {
    margin: 14px 12px 4px;
    font-size: .68rem;
    letter-spacing: .08em;
    color: var(--muted);
  }
  .group:first-child .group-label { margin-top: 0; }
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
    gap: 26px;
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
    .group-label,
    .group:first-child .group-label {
      margin: 12px 16px 6px;
    }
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
    .appearance-row {
      grid-template-columns: minmax(0, 1fr);
      gap: 8px;
    }
    .segmented button {
      min-height: 44px;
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
    gap: 10px;
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 14px;
    background: var(--surface);
    border-radius: 10px;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
    padding: 9px 4px;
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
  .addon.off { opacity: .6; }
  .addon-open { display: flex; flex-direction: column; align-items: flex-start; gap: 4px; flex: 1; min-width: 0; padding: 0; border: 0; background: none; color: inherit; text-align: left; cursor: pointer; }
  .addon-title { font-size: 1.05rem; }
  .back-link { align-self: flex-start; }
  .kinds { display: flex; flex-wrap: wrap; gap: 4px; }
  .kind { padding: 1px 8px; border-radius: 999px; background: var(--surface-2); color: var(--text); font-size: 0.72rem; font-weight: 600; }
  .kind.off { color: var(--faint); text-decoration: line-through; }
  .compact-row { padding: 6px 6px 6px 12px; align-items: center; }
  .compact-row .field { flex: 1; min-width: 0; }
  .btn.on { background: var(--surface-2); }
  .field-label { display: flex; flex-direction: column; gap: 4px; font-size: 0.85rem; color: var(--muted); }
  .link-row { width: 100%; border: 0; color: inherit; text-align: left; align-items: center; cursor: pointer; }
  .clamp { display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .addon-head { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; }
  .addon .actions, section > .actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .toggle.compact { width: auto; }
  .error { color: var(--danger, #e5484d); }
  .reorder { display: flex; gap: 4px; margin-left: auto; }
  .store-section { display: flex; align-items: center; gap: 10px; }
  .store-section .toggle { flex: 1; min-width: 0; }
  .reorder .btn { min-width: 36px; padding: 5px; }
  .slider {
    width: 100%;
    accent-color: var(--accent);
    margin: 0 0 6px;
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
    border: 0;
    background: var(--surface);
    border-radius: 10px;
    padding: 12px 14px;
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
  .preview-glyphs {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
    padding: 4px 2px;
    font-size: 0.85rem;
    color: var(--muted);
  }
  .preview-glyphs span {
    display: inline-flex;
    align-items: center;
    gap: 7px;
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
