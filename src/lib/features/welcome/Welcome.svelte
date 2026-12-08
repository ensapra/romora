<script lang="ts">
  import Logo from "$lib/ui/Logo.svelte";
  import FolderList from "$lib/components/FolderList.svelte";
  import { api, pickLibraryFolder, type AndroidPermission, type AndroidPermissions, type FolderScan, type ServerInfo } from "$lib/api/api";
  import { platform } from "$lib/platform/platform.svelte";

  import { onMount } from "svelte";
  import { focusFirst, onAction } from "$lib/state/gamepad.svelte";
  import HintBar from "$lib/ui/HintBar.svelte";

  let { canPickFolder = true, onDone }: { canPickFolder?: boolean; onDone: () => void } = $props();

  // 1. RomM: yes (address, then sign-in) or no.  2. Local folders: games, saves, BIOS, emulators, ports.
  // Android ends with the permissions emulators need, asked up front.
  type Step = "romm" | "romm-address" | "romm-signin" | "folders" | "permissions";
  let step = $state<Step>("romm");
  let history = $state<Step[]>([]);
  let busy = $state(false);
  let error = $state("");

  let useRomm = $state(true);
  let signedIn = $state(false);
  let address = $state("");
  let server = $state<ServerInfo | null>(null);
  let username = $state("");
  let password = $state("");

  /** Without RomM, where games are read from: the games folder, or one picked where folders can't be changed. */
  let picked = $state<{ label: string; scan: FolderScan } | null>(null);

  const android = $derived(platform.info.os === "android");
  const stages = $derived(["RomM", "Folders", ...(android ? ["Permissions"] : [])]);
  const stage = $derived(step === "folders" ? 1 : step === "permissions" ? 2 : 0);

  /** Android: what the player has allowed so far. Re-read when they come back from settings. */
  let permissions = $state<AndroidPermissions | null>(null);
  const permissionRows: { kind: AndroidPermission; label: string; why: string }[] = [
    { kind: "install_apps", label: "Install apps", why: "Romora installs emulators and its own updates. You still confirm each install." },
    { kind: "all_files", label: "All files access", why: "Games and saves go in a shared Romora folder, so emulators can open them and saves sync." },
  ];
  const refreshPermissions = () => api.androidPermissions().then((p) => (permissions = p)).catch(() => {});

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
    const onVisible = () => {
      if (document.visibilityState === "visible" && step === "permissions") void refreshPermissions();
    };
    document.addEventListener("visibilitychange", onVisible);
    const stopActions = onAction((a) => {
      if (a !== "back" || busy || !history.length) return;
      if (document.activeElement instanceof HTMLInputElement) document.activeElement.blur();
      back();
      return true;
    });
    return () => {
      document.removeEventListener("visibilitychange", onVisible);
      stopActions();
    };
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

  function confirmRomm() {
    if (!useRomm) go("folders");
    else if (signedIn) go("folders");
    else go("romm-address");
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
      signedIn = true;
      go("folders");
    });

  /** Where folders can't be changed (Android), games without RomM come from a folder picked here. */
  const pickGames = () =>
    run(async () => {
      const choice = await pickLibraryFolder();
      if (!choice) return;
      picked = { label: typeof choice === "string" ? choice : choice.label, scan: await api.setLocalFolder(choice) };
    });

  /** RomM syncs saves; without it, games are read from the games folder and saves stay here. */
  const finish = () =>
    run(async () => {
      if (useRomm && signedIn) await api.setSaveTarget("romm");
      else {
        await api.setSaveTarget("folder");
        if (!picked) {
          const games = (await api.storageFolders()).find((f) => f.place === "roms");
          if (!games) throw "Choose your games folder first.";
          await api.setLocalFolder(games.path);
        }
      }
      if (!android) return onDone();
      permissions = await api.androidPermissions();
      if (permissions.install_apps && permissions.all_files) onDone();
      else go("permissions");
    });

  const allow = (kind: AndroidPermission) => run(() => api.openAndroidPermission(kind));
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

    {#if step === "romm"}
      <h1>Do you use RomM?</h1>
      <p class="muted">A RomM server can hold your games, saves and BIOS files, and sync saves between devices.</p>
      <div class="choices">
        <button class="choice" class:on={useRomm} aria-pressed={useRomm} onclick={() => (useRomm = true)}>
          <span class="label">Yes, use RomM</span>
          <span class="muted small">Sign in next. Games, saves and BIOS files come from your server.</span>
        </button>
        <button class="choice" class:on={!useRomm} aria-pressed={!useRomm} onclick={() => (useRomm = false)}>
          <span class="label">No, only this device</span>
          <span class="muted small">Games come from a folder here. You can add RomM later in Settings.</span>
        </button>
      </div>
      <div class="actions"><button class="btn primary" onclick={confirmRomm}>Continue</button></div>
    {/if}

    {#if step === "romm-address"}
      <h1>Connect to RomM</h1>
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

    {#if step === "folders"}
      <h1>Where should your files go?</h1>
      <p class="muted">
        Pick folders you already use if you like. Games keep RomM's layout, one folder per console. Romora only adds
        to them and never moves, replaces or deletes anything that's there.
      </p>
      <FolderList canPick={canPickFolder} places={["roms", "saves", "bios", "emulators", "recomps"]} ask={false} />
      {#if !useRomm && !canPickFolder}
        {#if picked}
          <p class="found">Found <strong>{picked.scan.games}</strong> games on <strong>{picked.scan.platforms}</strong> consoles in {picked.label}.</p>
        {/if}
        <button class="btn" onclick={pickGames} disabled={busy}>{picked ? "Choose another games folder" : "Choose your games folder"}</button>
      {/if}
      {#if error}<p class="error">{error}</p>{/if}
      <div class="actions">
        <button class="btn ghost" onclick={back}>Back</button>
        <button class="btn primary" onclick={finish} disabled={busy || (!useRomm && !canPickFolder && !picked)}>Finish</button>
      </div>
    {/if}

    {#if step === "permissions"}
      <h1>Allow what emulators need</h1>
      <p class="muted">Android asks for these once. Allow them now so games don't stop on them later.</p>
      <ul class="permissions">
        {#each permissionRows as row (row.kind)}
          <li>
            <div>
              <span class="label">{row.label}</span>
              <span class="muted small">{row.why}</span>
            </div>
            {#if permissions?.[row.kind]}
              <span class="allowed" aria-label="{row.label} allowed">Allowed</span>
            {:else}
              <button class="btn" onclick={() => allow(row.kind)} disabled={busy}>Allow</button>
            {/if}
          </li>
        {/each}
      </ul>
      {#if error}<p class="error">{error}</p>{/if}
      <div class="actions">
        <button class="btn ghost" onclick={back}>Back</button>
        <button class="btn primary" onclick={onDone}>{permissions?.install_apps && permissions?.all_files ? "Finish" : "Skip for now"}</button>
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
    font-size: var(--font-small);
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
  .label {
    font-weight: 600;
    font-size: var(--font-lg);
  }
  .permissions {
    list-style: none;
    margin: 18px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .permissions li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 16px 20px;
    background: var(--surface);
    border-radius: var(--radius);
  }
  .permissions li div {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .permissions .btn {
    flex: none;
  }
  .allowed {
    flex: none;
    color: var(--accent);
    font-weight: 600;
  }
  .steps {
    display: flex;
    gap: 6px;
    margin-bottom: 4px;
  }
  .steps span {
    height: 4px;
    width: 32px;
    border-radius: var(--radius-2xs);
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
  .choice.on {
    border-color: var(--accent);
  }
  .stage {
    font-size: var(--font-caption);
    color: var(--muted);
    margin: -8px 0 0;
  }
  .found strong {
    color: var(--accent);
  }
</style>
