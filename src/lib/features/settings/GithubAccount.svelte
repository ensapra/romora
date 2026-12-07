<script lang="ts">
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import { onMount } from "svelte";
  import { openUrl } from "$lib/api/api";
  import { cancelSignIn, github, loadGithub, signIn, signOut } from "$lib/state/github.svelte";

  onMount(() => {
    if (!github.loaded) loadGithub();
  });
</script>

{#if !github.loaded}
  <p class="muted small">Checking...</p>
{:else if !github.available}
  <p class="muted small">GitHub sign-in is not available in this build. Favourites still work on this device.</p>
{:else if github.code}
  <div class="code-box">
    <p class="muted small">Enter this code on GitHub to sign in</p>
    <strong class="code">{github.code.user_code}</strong>
    <div class="action-row">
      <button class="btn primary" onclick={() => github.code && openUrl(github.code.verification_uri)}>Open GitHub</button>
      <button class="btn ghost" onclick={cancelSignIn}>Cancel</button>
    </div>
  </div>
{:else if github.login}
  <SettingRow>
    {#snippet caption()}<span>Signed in as</span>{/snippet}
    <span class="setting-value">
      <span>{github.login}</span>
      <button class="btn ghost compact-btn" onclick={signOut}>Sign out of GitHub</button>
    </span>
  </SettingRow>
{:else}
  <p class="muted small">Sign in to keep your settings and favourites in a secret gist on your GitHub account.</p>
  <button class="btn" onclick={signIn}>Sign in with GitHub</button>
{/if}
{#if github.error}<p class="error small">{github.error}</p>{/if}

<style>
  .code-box {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px;
    border-radius: var(--radius-card);
    background: var(--surface-2);
  }
  .code {
    font-size: 1.6rem;
    letter-spacing: 0.12em;
    font-variant-numeric: tabular-nums;
  }
  .small {
    font-size: var(--font-small);
    margin: 0;
  }
</style>
