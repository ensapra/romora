<script lang="ts">
  import Logo from "./Logo.svelte";
  import FolderList from "./FolderList.svelte";
  import { api, pickFolder, type FolderScan, type ServerInfo } from "./api";

  import { onMount } from "svelte";
  import { focusFirst, onAction } from "./gamepad.svelte";
  import HintBar from "./HintBar.svelte";

  let { canPickFolder = true, onDone }: { canPickFolder?: boolean; onDone: () => void } = $props();

  type Step = "choose" | "romm-address" | "romm-signin" | "romm-storage" | "local-folder";
  let step = $state<Step>("choose");
  let busy = $state(false);
  let error = $state("");

  let address = $state("");
  let server = $state<ServerInfo | null>(null);
  let username = $state("");
  let password = $state("");

  let folder = $state<string | null>(null);
  let scan = $state<FolderScan | null>(null);

  const flow = $derived(step.startsWith("romm") ? ["romm-address", "romm-signin", "romm-storage"] : ["local-folder"]);
  const position = $derived(flow.indexOf(step));

  function go(next: Step) {
    error = "";
    step = next;
  }

  onMount(() => {
    focusFirst();
    return onAction((a) => {
      if (a !== "back" || busy || step === "romm-storage") return;
      if (document.activeElement instanceof HTMLInputElement) document.activeElement.blur();
      if (step === "romm-signin") go("romm-address");
      else if (step !== "choose") go("choose");
      else return;
      queueMicrotask(() => focusFirst());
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

  const checkAddress = () =>
    run(async () => {
      server = await api.rommProbe(address);
      go("romm-signin");
    });

  const signIn = () =>
    run(async () => {
      await api.rommLogin(server!.url, username, password);
      password = "";
      go("romm-storage");
    });

  const chooseFolder = () =>
    run(async () => {
      const picked = await pickFolder();
      if (!picked) return;
      folder = picked;
      scan = await api.setLocalFolder(picked);
    });
</script>

<div class="welcome">
  <div class="panel">
    <Logo full class="logo" />

    {#if step === "choose"}
      <h1>Where are your games?</h1>
      <p class="muted">You can change this later in Settings.</p>
      <div class="choices">
        <button class="choice" onclick={() => go("romm-address")}>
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
            {canPickFolder ? "Use games you already have, sorted into one folder per console." : "Coming soon on this device."}
          </span>
        </button>
      </div>
    {:else}
      <div class="steps" aria-label="Step {position + 1} of {flow.length}">
        {#each flow as _, i}
          <span class:on={i <= position}></span>
        {/each}
      </div>
    {/if}

    {#if step === "romm-address"}
      <h1>Connect to RomM</h1>
      <p class="muted">The address you open RomM at in your browser.</p>
      <form onsubmit={(e) => (e.preventDefault(), checkAddress())}>
        <input class="field" placeholder="romm.example.com or 192.168.1.20:8080" bind:value={address} autocomplete="url" />
        {#if error}<p class="error">{error}</p>{/if}
        <div class="actions">
          <button type="button" class="btn ghost" onclick={() => go("choose")}>Back</button>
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
          <button type="button" class="btn ghost" onclick={() => go("romm-address")}>Back</button>
          <button class="btn primary" disabled={busy || !username.trim() || !password}>{busy ? "Signing in…" : "Sign in"}</button>
        </div>
      </form>
    {/if}

    {#if step === "romm-storage"}
      <h1>Where should things go?</h1>
      <p class="muted">The defaults suit most people. You can change these later in Settings, and Romora moves what's there for you.</p>
      <FolderList canPick={canPickFolder} />
      <div class="actions">
        <button class="btn primary" onclick={onDone}>Continue</button>
      </div>
    {/if}

    {#if step === "local-folder"}
      <h1>Choose your games folder</h1>
      <p class="muted">Romora expects one folder per console inside it, for example:</p>
      <pre class="tree">Games/
  snes/   Chrono Quest.sfc
  psx/    Iron Lanterns.chd
  n64/    Neon Rally 64.z64</pre>
      {#if scan}
        <p class="found">Found <strong>{scan.games}</strong> games on <strong>{scan.platforms}</strong> consoles in {folder}.</p>
      {/if}
      {#if error}<p class="error">{error}</p>{/if}
      <div class="actions">
        <button class="btn ghost" onclick={() => go("choose")}>Back</button>
        {#if scan}
          <button class="btn" onclick={chooseFolder} disabled={busy}>Choose another</button>
          <button class="btn primary" onclick={onDone}>Continue</button>
        {:else}
          <button class="btn primary" onclick={chooseFolder} disabled={busy}>{busy ? "Scanning…" : "Choose folder"}</button>
        {/if}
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
  .found strong {
    color: var(--accent);
  }
</style>
