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
  <div class="row">
    <span>Signed in as</span>
    <span class="muted">{account.user}</span>
  </div>
  <div class="row">
    <span>Emulators</span>
    <span class="muted">{account.emulators ? "Signed in for you" : "Not signed in"}</span>
  </div>
  <p class="muted small">
    {#if account.emulators}
      DuckStation, PCSX2 and PPSSPP are signed in to RetroAchievements before each game, so unlocks count without
      signing in inside each emulator.
    {:else}
      Progress shows in each game's info. To have emulators signed in for you, sign in again with your password.
    {/if}
  </p>
  <div class="actions">
    <button class="btn" onclick={edit}>{account.emulators ? "Change" : "Sign emulators in"}</button>
    <button class="btn ghost" onclick={signOut}>Sign out</button>
  </div>
{:else}
  <p class="muted small">
    See your achievements in each game's info, and have emulators signed in for you. Your web API key is in your
    <button class="link" onclick={() => openUrl("https://retroachievements.org/settings")}>RetroAchievements settings</button>.
  </p>
  <form onsubmit={(e) => (e.preventDefault(), signIn())}>
    <input class="field" placeholder="User name" bind:value={user} autocomplete="username" />
    <input class="field" type="password" placeholder="Web API key" bind:value={apiKey} autocomplete="off" />
    <input class="field" type="password" placeholder="Password (optional)" bind:value={password} autocomplete="current-password" />
    <p class="muted small">
      The password is only used once, to sign emulators in, and is not kept. The key and the emulator sign-in stay on
      this device and are never synced.
    </p>
    <div class="actions">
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
    gap: 10px;
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: 12px;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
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
