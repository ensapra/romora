<script lang="ts">
  // Shown when a game can't be set up or played because BIOS files are missing:
  // which files, where they go, and a way to try again once they are there.
  import { onMount } from "svelte";
  import { api, type MissingBios } from "./api";
  import { focusFirst, onAction } from "./gamepad.svelte";
  import HintBar from "./HintBar.svelte";

  let {
    game,
    missing,
    onRetry,
    onClose,
  }: { game: string; missing: MissingBios; onRetry: () => Promise<MissingBios | null>; onClose: () => void } = $props();

  let busy = $state(false);
  let error = $state("");
  let password = $state("");
  let current = $state<MissingBios | null>(null);
  const m = $derived(current ?? missing);

  onMount(() => {
    const previous = document.activeElement as HTMLElement | null;
    queueMicrotask(() => focusFirst("[data-primary]"));
    const off = onAction((a) => {
      if (a === "back") {
        onClose();
        return true;
      }
    });
    return () => {
      off();
      previous?.focus({ preventScroll: true });
    };
  });

  async function retry() {
    busy = true;
    error = "";
    try {
      if (m.sign_in) {
        if (!password) throw "Enter your RomM password to sign in again.";
        await api.rommSignInAgain(password);
        password = "";
      }
      const still = await onRetry();
      if (still) current = still;
      else onClose();
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="scrim" onclick={onClose} role="presentation"></div>
<div class="panel" data-nav-scope role="dialog" aria-label="BIOS needed for {game}">
  <p class="kicker">BIOS needed</p>
  <h2>{game} needs a BIOS to play with {m.emulator}</h2>
  <p class="muted lead">{m.message}</p>

  <ul>
    {#each m.missing as b (b.name)}
      <li>
        <strong>{b.name}</strong>
        {#if b.hint}<span class="muted">{b.hint}</span>{/if}
        <span class="files">
          {#each b.files as f (f)}<code>{f}</code>{/each}
        </span>
      </li>
    {/each}
  </ul>

  {#if m.sign_in}
    <p class="muted small">
      Your RomM server may have it, but Romora's sign-in is from before it could read firmware. Sign in again to let
      it look.
    </p>
    <input type="password" placeholder="RomM password" bind:value={password} autocomplete="current-password" />
  {:else}
    <p class="muted small">
      Put it in <code class="path">{m.folder}</code>, or add it to your RomM server's firmware for this console.
    </p>
  {/if}

  {#if error}<p class="error">{error}</p>{/if}

  <div class="actions">
    <button class="btn primary" data-primary onclick={retry} disabled={busy}>
      {busy ? "Checking…" : m.sign_in ? "Sign in and check" : "Check again"}
    </button>
    <button class="btn" onclick={() => api.openBiosFolder(m.system).catch((e) => (error = String(e)))}>Open BIOS folder</button>
    <button class="btn ghost" onclick={onClose}>Close</button>
  </div>
</div>

<HintBar hints={[{ action: "confirm", label: "Select" }, { action: "back", label: "Close" }]} />

<style>
  .scrim {
    position: fixed;
    inset: 0;
    background: rgba(6, 7, 10, 0.72);
    backdrop-filter: blur(6px);
    z-index: 20;
  }
  .panel {
    position: fixed;
    z-index: 21;
    inset: 0;
    margin: auto;
    width: min(560px, calc(100% - 32px));
    height: fit-content;
    max-height: calc(100% - 48px);
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 26px;
    background: var(--surface);
    border-radius: 20px;
    animation: rise 0.2s ease-out;
  }
  .kicker {
    margin: 0;
    color: var(--danger);
    font-size: 0.8rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
  }
  h2 {
    margin: -4px 0 0;
    font-size: 1.3rem;
    line-height: 1.25;
  }
  .lead {
    margin: 0;
    font-size: 0.9rem;
  }
  .small {
    margin: 0;
    font-size: 0.85rem;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 12px 14px;
    border-radius: 12px;
    background: var(--surface-2);
    font-size: 0.9rem;
  }
  .files {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 2px;
  }
  code {
    font-family: ui-monospace, "Cascadia Code", Consolas, monospace;
    font-size: 0.8rem;
    padding: 2px 6px;
    border-radius: 6px;
    background: var(--bg);
  }
  .path {
    word-break: break-all;
  }
  input {
    padding: 11px 14px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg);
  }
  .error {
    margin: 0;
    color: var(--danger);
    font-size: 0.88rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 4px;
  }
  .actions .ghost {
    margin-left: auto;
  }
</style>
