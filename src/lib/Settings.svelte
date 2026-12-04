<script lang="ts">
  import { onMount } from "svelte";
  import { fly } from "svelte/transition";
  import Logo from "./Logo.svelte";
  import { api, type BiosSource, type ConflictPolicy, type SaveTarget, type SetupState, type WindowMode } from "./api";
  import { focusFirst, onAction, pad } from "./gamepad.svelte";
  import { prefs, savePrefs, type ArtShape, type ButtonLayout, type Theme } from "./prefs.svelte";
  import Glyph from "./Glyph.svelte";
  import GithubAccount from "./GithubAccount.svelte";
  import RetroAchievementsAccount from "./RetroAchievementsAccount.svelte";
  import SyncSettings from "./SyncSettings.svelte";
  import HintBar from "./HintBar.svelte";
  import FolderList from "./FolderList.svelte";
  import BugReport from "./BugReport.svelte";
  import { ICON_CREDIT } from "./consoles";
  import { checkNow, download, isAndroid, restart, updates } from "./updater.svelte";
  import { inApp } from "./api";

  const layouts: { id: ButtonLayout; label: string }[] = [
    { id: "auto", label: "Auto" },
    { id: "xbox", label: "Xbox" },
    { id: "playstation", label: "PlayStation" },
    { id: "switch", label: "Switch" },
  ];

  const shapes: { id: ArtShape; label: string }[] = [
    { id: "tall", label: "Box" },
    { id: "square", label: "Square" },
    { id: "wide", label: "Wide" },
  ];
  const themes: { id: Theme; label: string }[] = [
    { id: "dark", label: "Dark" },
    { id: "light", label: "Light" },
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
  let folderArtwork = $state(false);
  async function toggleFolderArtwork() {
    const on = !folderArtwork;
    folderArtwork = on;
    try {
      await api.setFolderArtwork(on);
    } catch {
      folderArtwork = !on;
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

  function set<K extends keyof typeof prefs>(key: K, value: (typeof prefs)[K]) {
    prefs[key] = value;
    savePrefs();
  }

  function setLayout(id: ButtonLayout) {
    prefs.buttonLayout = id;
    savePrefs();
  }

  onMount(() => {
    if (setup.can_pick_folder)
      api.biosSetup().then((b) => ((biosSource = b.source), (biosRomm = b.romm_available))).catch(() => {});
    if (!isAndroid) api.windowMode().then((m) => (windowMode = m)).catch(() => {});
    if (setup.source === "local") api.folderArtwork().then((on) => (folderArtwork = on)).catch(() => {});
    if (setup.source === "romm") api.syncSettings().then((s) => (policy = s.conflict_policy)).catch(() => {});
    const previous = document.activeElement as HTMLElement | null;
    queueMicrotask(() => focusFirst());
    const off = onAction((a) => {
      if (a === "back" || a === "menu") {
        onClose();
        return true;
      }
    });
    return () => {
      off();
      previous?.focus({ preventScroll: true });
    };
  });

  let { setup, onClose, onChangeSource }: { setup: SetupState; onClose: () => void; onChangeSource: () => void } =
    $props();

  let confirming = $state(false);

  const pages = $derived(
    [
      { id: "appearance", label: "Appearance" },
      { id: "controller", label: "Controller" },
      { id: "library", label: "Library and saves" },
      { id: "github", label: "GitHub" },
      { id: "achievements", label: "Achievements" },
      { id: "updates", label: "Updates" },
      { id: "about", label: "About" },
      { id: "report", label: "Report a bug" },
    ],
  );
  let page = $state("appearance");
  const rommAvailable = $derived(setup.source === "romm" || !!setup.saves_romm_url);
  let saveTarget = $state<SaveTarget>("romm");
  $effect.pre(() => {
    saveTarget = setup.save_target;
  });

  async function setTarget(t: SaveTarget) {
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

  async function changeSource() {
    await api.resetSetup();
    onChangeSource();
  }
</script>

<div class="settings" aria-label="Settings" data-nav-scope>
  <nav class="side" aria-label="Settings sections">
    <h2>Settings</h2>
    <div class="pages">
      {#each pages as p (p.id)}
        <button class="page" class:on={page === p.id} aria-current={page === p.id ? "page" : undefined} onclick={() => (page = p.id)}>
          {p.label}
        </button>
      {/each}
    </div>
    <span class="version muted">Romora {version}</span>
  </nav>

  <div class="content">
    <header>
      <h2>{pages.find((p) => p.id === page)?.label}</h2>
      <button class="btn ghost" onclick={onClose}>Done</button>
    </header>

    {#key page}
    <div class="pane" in:fly={{ y: 8, duration: 180 }}>
    {#if page === "appearance"}
    <section>
      <h3 class="section-title">Theme</h3>
    <div class="segmented two" role="radiogroup" aria-label="Theme">
      {#each themes as t (t.id)}
        <button role="radio" aria-checked={prefs.theme === t.id} class:on={prefs.theme === t.id} onclick={() => set("theme", t.id)}>
          {t.label}
        </button>
      {/each}
    </div>
  
    </section>
    <section>
      <h3 class="section-title">Game grid</h3>
    <p class="muted small">Artwork shape</p>
    <div class="segmented three" role="radiogroup" aria-label="Artwork shape">
      {#each shapes as s (s.id)}
        <button role="radio" aria-checked={prefs.artShape === s.id} class:on={prefs.artShape === s.id} onclick={() => set("artShape", s.id)}>
          <span class="shape {s.id}"></span>{s.label}
        </button>
      {/each}
    </div>
    <p class="muted small slider-label"><span>Games per row</span><strong>{prefs.perRow}</strong></p>
    <input
      class="slider"
      type="range"
      min="2"
      max="10"
      step="1"
      aria-label="Games per row"
      value={prefs.perRow}
      oninput={(e) => set("perRow", Number(e.currentTarget.value))}
    />
    <button class="toggle" role="switch" aria-checked={prefs.showName} onclick={() => set("showName", !prefs.showName)}>
      <span>Show game name</span><span class="knob" class:on={prefs.showName}></span>
    </button>
    <button class="toggle" role="switch" aria-checked={prefs.showPlatform} onclick={() => set("showPlatform", !prefs.showPlatform)}>
      <span>Show console</span><span class="knob" class:on={prefs.showPlatform}></span>
    </button>
  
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
    {:else if page === "library"}
    <section>
      <h3 class="section-title">Source</h3>
    {#if setup.source === "romm"}
      <div class="row">
        <span>RomM server</span>
        <span class="muted">{setup.romm_url}</span>
      </div>
      <div class="row">
        <span>Signed in as</span>
        <span class="muted">{setup.username}</span>
      </div>
    {:else if setup.source === "local"}
      <div class="row">
        <span>Games folder</span>
        <span class="muted path">{setup.local_path}</span>
      </div>
      <button class="toggle" role="switch" aria-checked={folderArtwork} onclick={toggleFolderArtwork}>
        <span>Find artwork online</span><span class="knob" class:on={folderArtwork}></span>
      </button>
      <p class="muted small">
        Box art from libretro-thumbnails, matched by console and file name. Pictures you keep next to your games are always
        used. Romora only reads your games folder; artwork is kept in its own cache.
      </p>
    {/if}

    {#if confirming}
      <p class="muted small">
        {setup.source === "romm" ? "You'll be signed out. Downloaded games stay on this device." : "Your games folder is left as it is."}
      </p>
      <div class="actions">
        <button class="btn ghost" onclick={() => (confirming = false)}>Cancel</button>
        <button class="btn primary" onclick={changeSource}>Change library</button>
      </div>
    {:else}
      <button class="btn" onclick={() => (confirming = true)}>
        {setup.source === "romm" ? "Sign out or switch library" : "Switch library"}
      </button>
    {/if}
  
    </section>
    <section>
      <h3 class="section-title">Saves</h3>
      {#if rommAvailable}
        <div class="segmented two" role="radiogroup" aria-label="Where saves go">
          <button role="radio" aria-checked={saveTarget === "romm"} class:on={saveTarget === "romm"} onclick={() => setTarget("romm")}>
            Sync with RomM
          </button>
          <button role="radio" aria-checked={saveTarget === "folder"} class:on={saveTarget === "folder"} onclick={() => setTarget("folder")}>
            Only this device
          </button>
        </div>
      {:else}
        <p class="muted small">Saves stay on this device. To sync them, connect a RomM server with Switch library above.</p>
      {/if}
      {#if rommAvailable && saveTarget === "romm"}
        <p class="muted small">Saves sync with RomM when a game closes. When a save changed on both sides:</p>
        <div class="segmented" role="radiogroup" aria-label="When a save changed on both sides">
          {#each policies as p (p.id)}
            <button role="radio" aria-checked={policy === p.id} class:on={policy === p.id} onclick={() => setPolicy(p.id)}>
              {p.label}
            </button>
          {/each}
        </div>
        <p class="muted small">{policies.find((p) => p.id === policy)?.hint} A backup is kept before any save is replaced.</p>
      {/if}
    </section>
    {#if !isAndroid}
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
      <FolderList
        canPick={setup.can_pick_folder}
        places={setup.source === "romm" ? ["roms", "saves", "bios", "recomps", "emulators"] : ["saves", "bios", "recomps", "emulators"]}
      />
    </section>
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
        {:else if updates.status === "ready"}{updates.available} is ready. Restart to finish.
        {:else if updates.status === "error"}Couldn't check: {updates.error}
        {:else if updates.available}{updates.available} is available
        {:else if updates.lastChecked}Up to date
        {:else}Not checked yet{/if}
      </span>
      {#if updates.status === "ready"}
        <button class="btn primary small-btn" onclick={restart}>Restart now</button>
      {:else if updates.available && updates.status !== "downloading"}
        <button class="btn primary small-btn" onclick={download}>{isAndroid ? "Download" : "Update"}</button>
      {:else}
        <button class="btn small-btn" onclick={checkNow} disabled={!inApp || updates.status === "checking"}>Check for updates</button>
      {/if}
    </div>
    <button class="toggle" role="switch" aria-checked={prefs.autoCheck} onclick={() => set("autoCheck", !prefs.autoCheck)}>
      <span>Check for updates automatically</span><span class="knob" class:on={prefs.autoCheck}></span>
    </button>
    {#if !isAndroid}
      <button class="toggle" role="switch" aria-checked={prefs.autoInstall} onclick={() => set("autoInstall", !prefs.autoInstall)}>
        <span>Download updates automatically<span class="muted sub">Installed the next time you restart Romora</span></span>
        <span class="knob" class:on={prefs.autoInstall}></span>
      </button>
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
        <button class="btn ghost" onclick={() => (page = "report")}>Report a bug</button>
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
  .settings {
    z-index: 11;
    position: fixed;
    inset: var(--titlebar, 0px) 0 0 0;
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
  .side h2 {
    padding: 0 12px;
  }
  .pages {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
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
      grid-template-columns: 1fr;
      grid-template-rows: auto minmax(0, 1fr);
    }
    .side {
      border-right: 0;
      border-bottom: 1px solid var(--line);
      padding: 12px 14px 10px;
      gap: 10px;
    }
    .side h2,
    .version {
      display: none;
    }
    .pages {
      flex-direction: row;
      overflow-x: auto;
      scrollbar-width: none;
    }
    .page {
      white-space: nowrap;
    }
    .content {
      padding: 16px 16px 60px;
    }
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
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
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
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
  .slider-label {
    display: flex;
    justify-content: space-between;
  }
  .slider-label strong {
    color: var(--text);
  }
  .slider {
    width: 100%;
    accent-color: var(--accent);
    margin: 0 0 6px;
  }
  .segmented.three {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
  .segmented button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
  }
  .shape {
    display: inline-block;
    border: 1.6px solid currentColor;
    border-radius: 2px;
  }
  .shape.tall {
    width: 9px;
    height: 12px;
  }
  .shape.square {
    width: 11px;
    height: 11px;
  }
  .shape.wide {
    width: 14px;
    height: 8px;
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
  .actions {
    display: flex;
    gap: 8px;
    justify-content: flex-end;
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
