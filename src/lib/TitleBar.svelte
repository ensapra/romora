<script lang="ts">
  // Desktop window chrome drawn by Romora: a drag strip in the app's own colours and the
  // minimise / maximise / close buttons. The native title bar is turned off in tauri.conf.json.
  import { onMount } from "svelte";
  import { inApp } from "./api";
  import { isAndroid } from "./updater.svelte";

  // Shown in the web preview too, so the look can be judged there; the buttons do nothing.
  const show = !isAndroid;
  let maximized = $state(false);

  async function act(f: (w: import("@tauri-apps/api/window").Window) => Promise<void>) {
    if (!inApp) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await f(getCurrentWindow());
  }

  onMount(() => {
    if (!show) return;
    document.documentElement.style.setProperty("--titlebar", "32px");
    let off: (() => void) | undefined;
    act(async (w) => {
      maximized = await w.isMaximized();
      off = await w.onResized(async () => {
        maximized = await w.isMaximized();
      });
    });
    return () => off?.();
  });
</script>

{#if show}
  <div class="titlebar" data-tauri-drag-region>
    <div class="controls">
      <button aria-label="Minimise" tabindex="-1" onclick={() => act((w) => w.minimize())}>
        <svg viewBox="0 0 10 10"><path d="M0 5h10" /></svg>
      </button>
      <button aria-label={maximized ? "Restore" : "Maximise"} tabindex="-1" onclick={() => act((w) => w.toggleMaximize())}>
        {#if maximized}
          <svg viewBox="0 0 10 10"><path d="M2 2V0h8v8H8M0 2h8v8H0z" /></svg>
        {:else}
          <svg viewBox="0 0 10 10"><path d="M0 0h10v10H0z" /></svg>
        {/if}
      </button>
      <button class="close" aria-label="Close" tabindex="-1" onclick={() => act((w) => w.close())}>
        <svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" /></svg>
      </button>
    </div>
  </div>
  <div class="spacer"></div>
{/if}

<style>
  .titlebar {
    position: fixed;
    top: 0;
    left: 0;
    right: 0;
    height: 32px;
    z-index: 50;
    display: flex;
    justify-content: flex-end;
    background: var(--bg);
  }
  .spacer {
    height: 32px;
  }
  .controls {
    display: flex;
  }
  button {
    width: 46px;
    height: 32px;
    border: 0;
    background: transparent;
    color: var(--muted);
    display: grid;
    place-items: center;
    transition: background 0.12s, color 0.12s;
  }
  button:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .close:hover {
    background: #e81123;
    color: #fff;
  }
  svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1;
    shape-rendering: crispEdges;
  }
</style>
