<script lang="ts">
  import { onMount } from "svelte";
  import { api, openUrl, type RaAccount } from "./api";

  let account = $state<RaAccount | null>(null);
  let user = $state("");
  let apiKey = $state("");
  let password = $state("");
  let busy = $state(false);
  let error = $state("");
  let editing = $state(false);

  onMount(() => {
    api.raAccount().then((a) => (account = a)).catch((e) => (error = String(e)));
  });

  async function signIn() {
    busy = true;
    error = "";
    try {
      account = await api.raSignIn(user, apiKey, password || null);
      editing = false;
      apiKey = "";
      password = "";
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  async function signOut() {
    error = "";
    try {
      await api.raSignOut();
      account = { user: null, emulators: false };
    } catch (e) {
      error = String(e);
    }
  }

  function edit() {
    user = account?.user ?? "";
    editing = true;
  }
</script>

{#if !account}
  <p class="muted small">Checking...</p>
{:else if account.user && !editing}
  <div class="setting-row">
    <span>Account</span>
    <span class="value"><strong>{account.user}</strong><button class="btn ghost compact-btn" onclick={signOut}>Sign out</button></span>
  </div>
  <div class="setting-row" title={account.emulators ? "DuckStation, PCSX2 and PPSSPP are signed in before each game, so unlocks count" : "Sign in again with your password to have emulators signed in for you"}>
    <span>Emulators</span>
    <span class="value"><span class="muted">{account.emulators ? "Signed in for you" : "Not signed in"}</span><button class="btn ghost compact-btn" onclick={edit}>{account.emulators ? "Change" : "Sign in"}</button></span>
  </div>
{:else}
  <p class="muted small">
    See your achievements in each game's info, and have emulators signed in for you. Your web API key is in your
    <button class="link" onclick={() => openUrl("https://retroachievements.org/settings")}>RetroAchievements settings</button>.
  </p>
  <form onsubmit={(e) => (e.preventDefault(), signIn())}>
    <label class="setting-row"><span>User name</span><input class="field" bind:value={user} autocomplete="username" /></label>
    <label class="setting-row"><span>Web API key</span><input class="field" type="password" bind:value={apiKey} autocomplete="off" /></label>
    <label class="setting-row" title="Only used once, to sign emulators in; not kept"><span>Password <span class="muted">optional</span></span><input class="field" type="password" bind:value={password} autocomplete="current-password" /></label>
    <p class="muted small">The key and the emulator sign-in stay on this device and are never synced.</p>
    <div class="action-row end">
      {#if editing}<button type="button" class="btn ghost" onclick={() => (editing = false)}>Cancel</button>{/if}
      <button class="btn primary" disabled={busy || !user.trim() || !apiKey.trim()}>{busy ? "Signing in…" : "Sign in"}</button>
    </div>
  </form>
{/if}
{#if error}<p class="error small">{error}</p>{/if}

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .value { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-width: 0; }
  .value strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .small {
    font-size: 0.85rem;
    margin: 0;
  }
  .link {
    background: none;
    border: 0;
    padding: 0;
    color: var(--accent);
    font: inherit;
  }
</style>
