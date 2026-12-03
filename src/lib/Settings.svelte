<script lang="ts">
  import { onMount } from "svelte";
  import { api, type ConflictPolicy, type SetupState } from "./api";
  import { focusFirst, onAction, pad } from "./gamepad.svelte";
  import { prefs, savePrefs, type ArtShape, type ButtonLayout, type Theme } from "./prefs.svelte";
  import Glyph from "./Glyph.svelte";
  import GithubAccount from "./GithubAccount.svelte";
  import SyncSettings from "./SyncSettings.svelte";
  import HintBar from "./HintBar.svelte";
  import FolderList from "./FolderList.svelte";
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

  async function changeSource() {
    await api.resetSetup();
    onChangeSource();
  }
</script>

<div class="scrim" onclick={onClose} role="presentation"></div>
<aside class="sheet" aria-label="Settings" data-nav-scope>
  <header>
    <h2>Settings</h2>
    <button class="btn ghost" onclick={onClose}>Done</button>
  </header>

  <section>
    <h3>Appearance</h3>
    <div class="segmented two" role="radiogroup" aria-label="Theme">
      {#each themes as t (t.id)}
        <button role="radio" aria-checked={prefs.theme === t.id} class:on={prefs.theme === t.id} onclick={() => set("theme", t.id)}>
          {t.label}
        </button>
      {/each}
    </div>
  </section>

  <section>
    <h3>Controller</h3>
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

  <section>
    <h3>Game grid</h3>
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

  {#if setup.source === "romm"}
    <section>
      <h3>Storage</h3>
      <FolderList canPick={setup.can_pick_folder} />
    </section>

    <section>
      <h3>Saves</h3>
      <p class="muted small">Saves sync with RomM when a game closes. When a save changed on both sides:</p>
      <div class="segmented" role="radiogroup" aria-label="When a save changed on both sides">
        {#each policies as p (p.id)}
          <button role="radio" aria-checked={policy === p.id} class:on={policy === p.id} onclick={() => setPolicy(p.id)}>
            {p.label}
          </button>
        {/each}
      </div>
      <p class="muted small">{policies.find((p) => p.id === policy)?.hint} A backup is kept before any save is replaced.</p>
    </section>
  {/if}

  <section>
    <h3>GitHub</h3>
    <GithubAccount />
    <SyncSettings />
  </section>

  <section>
    <h3>Updates</h3>
    <div class="row">
      <span>Version</span>
      <span class="muted">{updates.current || (inApp ? "…" : "Preview")}</span>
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

  <section>
    <h3>Library</h3>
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
</aside>

<HintBar hints={[{ action: "confirm", label: "Select" }, { action: "back", label: "Close" }]} />

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.5);
    animation: fade 0.15s;
    z-index: 10;
  }
  .sheet {
    z-index: 11;
    position: fixed;
    top: var(--titlebar, 0px);
    right: 0;
    bottom: 0;
    width: min(420px, 100%);
    background: var(--bg);
    border-left: 1px solid var(--line);
    padding: 22px 24px;
    display: flex;
    flex-direction: column;
    gap: 24px;
    animation: slide 0.2s ease-out;
    overflow-y: auto;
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
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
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
</style>
