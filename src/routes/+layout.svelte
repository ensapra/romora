<script lang="ts">
  import { onMount } from "svelte";
  import "../app.css";
  import { logUncaughtErrors } from "$lib/utils/errorLog";
  import { platformInfo } from "$lib/api/api";
  import { initializePlatform, platform } from "$lib/platform/platform.svelte";
  logUncaughtErrors();
  let { children } = $props();

  function retryPlatform() {
    void initializePlatform(platformInfo).catch(() => {});
  }

  onMount(retryPlatform);
</script>

{#if platform.ready}
  {@render children()}
{:else if platform.error}
  <main class="platform-error" role="alert">
    <h1>Romora could not detect this device</h1>
    <p>{platform.error}</p>
    <button class="btn primary" onclick={retryPlatform}>Retry</button>
  </main>
{:else}
  <main class="platform-loading" aria-live="polite">Loading Romora…</main>
{/if}

<style>
  .platform-error,
  .platform-loading {
    min-height: 100vh;
    display: grid;
    align-content: center;
    justify-items: center;
    gap: 12px;
    padding: 24px;
    text-align: center;
  }
  .platform-error h1,
  .platform-error p {
    margin: 0;
  }
</style>
