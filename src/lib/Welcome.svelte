<script lang="ts">
  import Logo from "./Logo.svelte";
  import FolderList from "./FolderList.svelte";
  import { api, pickFolder, type FolderScan, type ServerInfo } from "./api";

  import { onMount } from "svelte";
  import { focusFirst, onAction } from "./gamepad.svelte";
  import HintBar from "./HintBar.svelte";

  let { canPickFolder = true, onDone }: { canPickFolder?: boolean; onDone: () => void } = $props();

  // 1. Games: a RomM server or a folder.  2. Saves: a folder, or synced with RomM.
  // 3. BIOS: from RomM, or only a folder.  4. Ports and emulators folders (computers only).
  type Step = "games" | "romm-address" | "romm-signin" | "games-folder" | "local-folder" | "saves" | "bios" | "apps";
  let step = $state<Step>("games");
  let history = $state<Step[]>([]);
  let busy = $state(false);
  let error = $state("");

  /** What the RomM sign-in is for. */
  let purpose = $state<"games" | "saves" | "bios">("games");
  let gamesFrom = $state<"romm" | "folder" | null>(null);
  let savesTo = $state<"romm" | "folder">("romm");
  let savesSignedIn = $state(false);
  let biosFrom = $state<"romm" | "folder">("romm");

  let address = $state("");
  let server = $state<ServerInfo | null>(null);
  let username = $state("");
  let password = $state("");

  let folder = $state<string | null>(null);
  let scan = $state<FolderScan | null>(null);

  const stages = $derived(["Games", "Saves", ...(canPickFolder ? ["BIOS", "Ports and emulators"] : [])]);
  const stage = $derived(
    step === "saves" || (purpose === "saves" && step.startsWith("romm"))
      ? 1
      : step === "bios" || (purpose === "bios" && step.startsWith("romm"))
        ? 2
        : step === "apps"
          ? 3
          : 0,
  );
  /** Signed in to RomM in an earlier step (games or saves), so BIOS files can come from it. */
  const rommReady = $derived(gamesFrom === "romm" || savesSignedIn || savesTo === "romm");

  function go(next: Step) {
    error = "";
    history = [...history, step];
    step = next;
    queueMicrotask(() => focusFirst());
  }

  function back() {
    if (!history.length || busy) return;
    error = "";
    step = history[history.length - 1];
    history = history.slice(0, -1);
    queueMicrotask(() => focusFirst());
  }

  onMount(() => {
    focusFirst();
    return onAction((a) => {
      if (a !== "back" || busy || !history.length) return;
      if (document.activeElement instanceof HTMLInputElement) document.activeElement.blur();
      back();
      return true;
    });
  });

  async function run(task: () => Promise<void>) {
    busy = true;
    error = "";
    try {
      await task();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function startRomm(p: "games" | "saves" | "bios") {
    purpose = p;
    password = "";
    go("romm-address");
  }

  const checkAddress = () =>
    run(async () => {
      server = await api.rommProbe(address);
      go("romm-signin");
    });

  const signIn = () =>
    run(async () => {
      if (purpose === "games") {
        await api.rommLogin(server!.url, username, password);
        gamesFrom = "romm";
        password = "";
        go("games-folder");
      } else {
        // The same sign-in serves saves and BIOS files when games come from a folder.
        await api.rommLoginSaves(server!.url, username, password);
        savesSignedIn = true;
        password = "";
        if (purpose === "saves") finishSaves();
        else await finishBios();
      }
    });

  const chooseFolder = () =>
    run(async () => {
      const picked = await pickFolder();
      if (!picked) return;
      folder = picked;
      scan = await api.setLocalFolder(picked);
      gamesFrom = "folder";
    });

  /** Saves step: RomM needs a sign-in when games come from a folder. */
  const confirmSaves = () =>
    run(async () => {
      if (savesTo === "romm" && gamesFrom !== "romm" && !savesSignedIn) {
        startRomm("saves");
        return;
      }
      await api.setSaveTarget(savesTo);
      finishSaves();
    });

  function finishSaves() {
    if (canPickFolder) {
      biosFrom = rommReady ? "romm" : "folder";
      go("bios");
    } else onDone();
  }

  /** BIOS step: RomM needs a sign-in when neither games nor saves use it. */
  const confirmBios = () =>
    run(async () => {
      if (biosFrom === "romm" && !rommReady) {
        startRomm("bios");
        return;
      }
      await finishBios();
    });

  async function finishBios() {
    await api.setBiosSource(biosFrom);
    go("apps");
  }
</script>

<div class="welcome">
  <div class="panel">
    <Logo full class="logo" />

    <div class="steps" aria-label="Step {stage + 1} of {stages.length}: {stages[stage]}">
      {#each stages as _, i}
        <span class:on={i <= stage}></span>
      {/each}
    </div>
    <p class="stage">Step {stage + 1} of {stages.length} · {stages[stage]}</p>

    {#if step === "games"}
      <h1>Where are your games?</h1>
      <p class="muted">You can change this later in Settings.</p>
      <div class="choices">
        <button class="choice" onclick={() => startRomm("games")}>
          <span class="icon">
            <svg viewBox="0 0 24 24"><path d="M4 6a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v3H4zM4 11h16v3H4zM4 16h16v2a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2z" /></svg>
          </span>
          <span class="label">RomM server</span>
          <span class="muted small">Browse your RomM library and download games when you want them.</span>
        </button>
        <button class="choice" onclick={() => go("local-folder")} disabled={!canPickFolder}>
          <span class="icon">
            <svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" /></svg>
          </span>
          <span class="label">Folder on this device</span>
          <span class="muted small">
            {canPickFolder ? "Use games you already have, laid out like a RomM library." : "Coming soon on this device."}
          </span>
        </button>
      </div>
    {/if}

    {#if step === "romm-address"}
      <h1>{purpose === "games" ? "Connect to RomM" : purpose === "saves" ? "Connect to RomM for saves" : "Connect to RomM for BIOS files"}</h1>
      <p class="muted">The address you open RomM at in your browser.</p>
      <form onsubmit={(e) => (e.preventDefault(), checkAddress())}>
        <input class="field" placeholder="romm.example.com or 192.168.1.20:8080" bind:value={address} autocomplete="url" />
        {#if error}<p class="error">{error}</p>{/if}
        <div class="actions">
          <button type="button" class="btn ghost" onclick={back}>Back</button>
          <button class="btn primary" disabled={busy || !address.trim()}>{busy ? "Checking…" : "Continue"}</button>
        </div>
      </form>
    {/if}

    {#if step === "romm-signin"}
      <h1>Sign in</h1>
      <p class="muted">
        Found RomM{server?.version ? ` ${server.version}` : ""} at <strong>{server?.url}</strong>. Use your RomM account.
      </p>
      <form onsubmit={(e) => (e.preventDefault(), signIn())}>
        <input class="field" placeholder="Username" bind:value={username} autocomplete="username" />
        <input class="field" type="password" placeholder="Password" bind:value={password} autocomplete="current-password" />
        {#if server?.insecure}
          <p class="warning">
            This connection is not encrypted. Anyone on your network could read your password. Only continue on a
            network you trust, or set up https for your RomM server.
          </p>
        {/if}
        {#if error}<p class="error">{error}</p>{/if}
        <div class="actions">
          <button type="button" class="btn ghost" onclick={back}>Back</button>
          <button class="btn primary" disabled={busy || !username.trim() || !password}>{busy ? "Signing in…" : "Sign in"}</button>
        </div>
      </form>
    {/if}

    {#if step === "games-folder"}
      <h1>Where should downloads go?</h1>
      <p class="muted">
        Games are kept the way RomM lays them out, one folder per console. Pick a folder that already has games in that
        layout and Romora uses them as they are. Nothing in it is moved or deleted.
      </p>
      <FolderList canPick={canPickFolder} places={["roms"]} ask={false} />
      <div class="actions">
        <button class="btn ghost" onclick={back}>Back</button>
        <button class="btn primary" onclick={() => go("saves")}>Continue</button>
      </div>
    {/if}

    {#if step === "local-folder"}
      <h1>Choose your games folder</h1>
      <p class="muted">Romora reads it the way RomM lays out a library, one folder per console:</p>
      <pre class="tree">Games/
  snes/   Chrono Trigger.sfc
  psx/    Spyro the Dragon.chd
  n64/    Banjo-Kazooie.z64</pre>
      <p class="muted small">Nothing in the folder is moved, renamed or deleted.</p>
      {#if scan}
        <p class="found">Found <strong>{scan.games}</strong> games on <strong>{scan.platforms}</strong> consoles in {folder}.</p>
      {/if}
      {#if error}<p class="error">{error}</p>{/if}
      <div class="actions">
        <button class="btn ghost" onclick={back}>Back</button>
        {#if scan}
          <button class="btn" onclick={chooseFolder} disabled={busy}>Choose another</button>
          <button class="btn primary" onclick={() => go("saves")}>Continue</button>
        {:else}
          <button class="btn primary" onclick={chooseFolder} disabled={busy}>{busy ? "Scanning…" : "Choose folder"}</button>
        {/if}
      </div>
    {/if}

    {#if step === "saves"}
      <h1>Where should saves go?</h1>
      <p class="muted">Saves are always kept in a folder on this device. RomM can keep a copy and sync it between devices.</p>
      <div class="choices">
        <button class="choice" class:on={savesTo === "romm"} aria-pressed={savesTo === "romm"} onclick={() => (savesTo = "romm")}>
          <span class="label">Sync with RomM</span>
          <span class="muted small">
            {gamesFrom === "romm" ? "Uses the RomM server you just signed in to." : "Sign in to a RomM server next."} Syncs when a game closes.
          </span>
        </button>
        <button class="choice" class:on={savesTo === "folder"} aria-pressed={savesTo === "folder"} onclick={() => (savesTo = "folder")}>
          <span class="label">Only on this device</span>
          <span class="muted small">Nothing leaves this device. You can turn on sync later.</span>
        </button>
      </div>
      <FolderList canPick={canPickFolder} places={["saves"]} ask={false} />
      {#if error}<p class="error">{error}</p>{/if}
      <div class="actions">
        <button class="btn ghost" onclick={back}>Back</button>
        <button class="btn primary" onclick={confirmSaves} disabled={busy}>Continue</button>
      </div>
    {/if}

    {#if step === "bios"}
      <h1>Where are your BIOS files?</h1>
      <p class="muted">
        Some emulators need a console's BIOS to start a game. Romora sets them up for you before a game starts, and tells
        you if one is missing.
      </p>
      <div class="choices">
        <button class="choice" class:on={biosFrom === "romm"} aria-pressed={biosFrom === "romm"} onclick={() => (biosFrom = "romm")}>
          <span class="label">From RomM</span>
          <span class="muted small">
            {rommReady ? "Uses your RomM server's firmware." : "Sign in to a RomM server next."} Fetched into the folder below when a game needs them.
          </span>
        </button>
        <button class="choice" class:on={biosFrom === "folder"} aria-pressed={biosFrom === "folder"} onclick={() => (biosFrom = "folder")}>
          <span class="label">Only this folder</span>
          <span class="muted small">Put them in yourself, one folder per console, like RomM's bios folder.</span>
        </button>
      </div>
      <FolderList canPick={canPickFolder} places={["bios"]} ask={false} />
      {#if error}<p class="error">{error}</p>{/if}
      <div class="actions">
        <button class="btn ghost" onclick={back}>Back</button>
        <button class="btn primary" onclick={confirmBios} disabled={busy}>Continue</button>
      </div>
    {/if}

    {#if step === "apps"}
      <h1>Ports and emulators</h1>
      <p class="muted">
        Where Romora installs them. Pick folders you already use if you like: Romora only adds its own folders and never
        replaces or deletes anything that's there.
      </p>
      <FolderList canPick={canPickFolder} places={["recomps", "emulators"]} ask={false} />
      <div class="actions">
        <button class="btn ghost" onclick={back}>Back</button>
        <button class="btn primary" onclick={onDone}>Finish</button>
      </div>
    {/if}
  </div>
</div>

<HintBar hints={[{ action: "confirm", label: "Select" }, { action: "back", label: "Back" }]} />

<style>
  .welcome {
    min-height: calc(100vh - var(--titlebar, 0px));
    display: grid;
    place-items: center;
    padding: 32px 20px;
  }
  .panel {
    width: min(560px, 100%);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  :global(.logo) {
    height: 34px;
    align-self: flex-start;
    margin-bottom: 28px;
  }
  h1 {
    font-size: 1.7rem;
    font-weight: 650;
    letter-spacing: -0.01em;
    margin: 0;
  }
  p {
    margin: 0;
  }
  .small {
    font-size: 0.88rem;
    line-height: 1.4;
  }
  .choices {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
    margin-top: 18px;
  }
  @media (max-width: 520px) {
    .choices {
      grid-template-columns: 1fr;
    }
  }
  .choice {
    text-align: left;
    background: var(--surface);
    border: 2px solid transparent;
    border-radius: var(--radius);
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    transition: border-color 0.15s, background 0.15s;
  }
  .choice:hover:not(:disabled),
  .choice:focus-visible {
    border-color: var(--accent);
    outline: none;
  }
  .icon {
    width: 38px;
    height: 38px;
    border-radius: 10px;
    background: var(--surface-2);
    display: grid;
    place-items: center;
    margin-bottom: 6px;
  }
  .icon svg {
    width: 20px;
    height: 20px;
    fill: var(--accent);
  }
  .label {
    font-weight: 600;
    font-size: 1.05rem;
  }
  .steps {
    display: flex;
    gap: 6px;
    margin-bottom: 4px;
  }
  .steps span {
    height: 4px;
    width: 32px;
    border-radius: 2px;
    background: var(--line);
    transition: background 0.2s;
  }
  .steps span.on {
    background: var(--accent);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: 10px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 10px;
  }
  .actions .ghost {
    margin-right: auto;
  }
  .tree {
    background: var(--surface);
    border-radius: 10px;
    padding: 14px 16px;
    margin: 0;
    color: var(--muted);
    font-size: 0.85rem;
  }
  .choice.on {
    border-color: var(--accent);
  }
  .stage {
    font-size: 0.8rem;
    color: var(--muted);
    margin: -8px 0 0;
  }
  .found strong {
    color: var(--accent);
  }
</style>
