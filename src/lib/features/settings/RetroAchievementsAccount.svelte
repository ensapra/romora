<script lang="ts">
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import { onMount } from "svelte";
  import { api, openUrl, type RaAccount } from "$lib/api/api";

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
  <SettingRow>
    {#snippet caption()}<span>Account</span>{/snippet}
    <span class="setting-value"><strong>{account.user}</strong><button class="btn ghost compact-btn" onclick={signOut}>Sign out</button></span>
  </SettingRow>
  <SettingRow title={account.emulators ? "DuckStation, PCSX2 and PPSSPP are signed in before each game, so unlocks count" : "Sign in again with your password to have emulators signed in for you"}>
    {#snippet caption()}<span>Emulators</span>{/snippet}
    <span class="setting-value"><span class="muted">{account.emulators ? "Signed in for you" : "Not signed in"}</span><button class="btn ghost compact-btn" onclick={edit}>{account.emulators ? "Change" : "Sign in"}</button></span>
  </SettingRow>
{:else}
  <p class="muted small">
    See your achievements in each game's info, and have emulators signed in for you. Your web API key is in your
    <button class="link" onclick={() => openUrl("https://retroachievements.org/settings")}>RetroAchievements settings</button>.
  </p>
  <form onsubmit={(e) => (e.preventDefault(), signIn())}>
    <SettingRow controlId="ra-user-name">
      {#snippet caption()}<span>User name</span>{/snippet}
      <input id="ra-user-name" aria-label="User name" class="field" bind:value={user} autocomplete="username" />
    </SettingRow>
    <SettingRow controlId="ra-web-api-key">
      {#snippet caption()}<span>Web API key</span>{/snippet}
      <input id="ra-web-api-key" aria-label="Web API key" class="field" type="password" bind:value={apiKey} autocomplete="off" />
    </SettingRow>
    <SettingRow title="Only used once, to sign emulators in; not kept" controlId="ra-password">
      {#snippet caption()}<span>Password <span class="muted">optional</span></span>{/snippet}
      <input id="ra-password" aria-label="Password" class="field" type="password" bind:value={password} autocomplete="current-password" />
    </SettingRow>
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
    gap: var(--settings-row-gap);
  }
  .small {
    font-size: var(--font-small);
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
