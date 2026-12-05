<script lang="ts">
  // Desktop window chrome drawn by Romora: a drag strip in the app's own colours and the
  // minimise / maximise / close buttons. The native title bar is turned off in tauri.conf.json.
  // macOS keeps its own traffic-light buttons over the strip (tauri.macos.conf.json), so only
  // the strip is drawn there.
  import { onMount } from "svelte";
  import { inApp } from "./api";
  import { platform, platformReady } from "./platform.svelte";

  // Shown in the web preview too, so the look can be judged there; the buttons do nothing.
  const show = $derived(platform.info.os !== "android" && platform.info.os !== "ios");
  let maximized = $state(false);
  // On Windows, use the system's own caption glyphs so the buttons match native ones exactly.
  const windows = $derived(platform.info.os === "windows");
  // Only the app has the native buttons; the web preview on a Mac keeps Romora's own.
  const mac = $derived(inApp && platform.info.os === "macos");
  const controls = $derived(platform.info.capabilities.window_controls);

  async function act(f: (w: import("@tauri-apps/api/window").Window) => Promise<void>) {
    if (!inApp || !platform.info.capabilities.window_controls) return;
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await f(getCurrentWindow());
  }

  onMount(() => {
    let disposed = false;
    let off: (() => void) | undefined;
    void platformReady().then(async () => {
      if (disposed || !show) return;
      document.documentElement.style.setProperty("--titlebar", "32px");
      if (!inApp || !platform.info.capabilities.window_controls || mac) return;
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      const w = getCurrentWindow();
      if (disposed) return;
      maximized = await w.isMaximized();
      const listener = await w.onResized(async () => {
        maximized = await w.isMaximized();
      });
      if (disposed) await listener();
      else off = listener;
    }).catch(() => {});
    return () => { disposed = true; off?.(); };
  });
</script>

{#if show}
  <div class="titlebar" data-tauri-drag-region>
    {#if !mac && controls}<div class="controls" class:native={windows}>
      <button aria-label="Minimise" tabindex="-1" onclick={() => act((w) => w.minimize())}>
        {#if windows}<span class="glyph">&#xE921;</span>{:else}<svg viewBox="0 0 10 10"><path d="M0 5.5h10" /></svg>{/if}
      </button>
      <button aria-label={maximized ? "Restore" : "Maximise"} tabindex="-1" onclick={() => act((w) => w.toggleMaximize())}>
        {#if windows}
          <span class="glyph">{maximized ? "" : ""}</span>
        {:else if maximized}
          <svg viewBox="0 0 10 10"><path d="M2.5 2.5V.5h7v7h-2M.5 2.5h7v7h-7z" /></svg>
        {:else}
          <svg viewBox="0 0 10 10"><path d="M.5 .5h9v9h-9z" /></svg>
        {/if}
      </button>
      <button class="close" aria-label="Close" tabindex="-1" onclick={() => act((w) => w.close())}>
        {#if windows}<span class="glyph">&#xE8BB;</span>{:else}<svg viewBox="0 0 10 10"><path d="M0 0l10 10M10 0L0 10" /></svg>{/if}
      </button>
    </div>{/if}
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
  .glyph {
    font-family: "Segoe Fluent Icons", "Segoe MDL2 Assets";
    font-size: 10px;
    line-height: 1;
    font-weight: 400;
  }
  svg {
    width: 10px;
    height: 10px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1;
    overflow: visible;
  }
</style>
