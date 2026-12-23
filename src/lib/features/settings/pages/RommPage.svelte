<script lang="ts">
  import { onMount } from "svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import ConfirmButton from "$lib/ui/ConfirmButton.svelte";
  import { api, type SetupState } from "$lib/api/api";
  import StatusDot from "$lib/ui/StatusDot.svelte";
  import { refreshAll } from "$lib/state/refresh.svelte";
  import { checkRomm, reportRomm, romm } from "$lib/state/rommStatus.svelte";

  // RomM has its own section for now (Pau 2026-12-07); later it moves to an Addon SDK.
  let { setup, onConnectionChanged }: { setup: SetupState; onConnectionChanged: () => Promise<void> } = $props();

  let rommUrl = $state("");
  let rommUser = $state("");
  let rommPassword = $state("");
  let rommSignedIn = $state(false);
  let connectionAction = $state<"connect" | "disconnect" | null>(null);
  let rommNote = $state<{ ok: boolean; text: string } | null>(null);
  async function connectRomm() {
    connectionAction = "connect";
    rommNote = null;
    try {
      const signedIn = !!rommPassword;
      if (signedIn) {
        // The status line above says how the saved connection is; a new sign-in that fails says so here.
        const r = await api.rommConnect(rommUrl.trim(), rommUser.trim(), rommPassword);
        reportRomm(r.ok, r.message);
        rommPassword = "";
        rommSignedIn = true;
        await onConnectionChanged();
      } else {
        await refreshAll({ quiet: true });
      }
    } catch (e) {
      rommNote = { ok: false, text: String(e) };
    } finally {
      connectionAction = null;
    }
  }

  async function disconnectRomm() {
    connectionAction = "disconnect";
    rommNote = null;
    try {
      await api.rommDisconnect();
      rommUrl = "";
      rommUser = "";
      rommPassword = "";
      rommSignedIn = false;
      await onConnectionChanged();
      rommNote = { ok: true, text: "Disconnected from RomM. Local games and saves are kept." };
    } catch (e) {
      rommNote = { ok: false, text: String(e) };
    } finally {
      connectionAction = null;
    }
  }

  // "Checked 2 min ago" stays true while the page is open.
  let now = $state(Date.now());
  function ago(t: number) {
    const s = Math.max(0, Math.round((now - t) / 1000));
    return s < 10 ? "just now" : s < 60 ? `${s} s ago` : s < 3600 ? `${Math.round(s / 60)} min ago` : `${Math.round(s / 3600)} h ago`;
  }
  const statusTitle = $derived(
    romm.state === "ok" ? "Connected" : romm.state === "error" ? "Not connected" : "Checking…",
  );

  onMount(() => {
    const clock = setInterval(() => (now = Date.now()), 10_000);
    if (Date.now() - romm.checkedAt > 30_000) void checkRomm();
    api.rommAccount().then((a) => { if (a) { rommUrl = a.url; rommUser = a.username; rommSignedIn = true; } }).catch(() => {});
    return () => clearInterval(clock);
  });
</script>

<SettingGroup heading="Connection">
  {#if romm.state !== "off"}
    <!-- Checked on its own every few minutes and whenever Romora comes back into view. -->
    <div class="romm-status" class:error={romm.state === "error"} role="status" aria-live="polite">
      <StatusDot state={romm.state} />
      <div class="text">
        <strong>{statusTitle}</strong>
        {#if romm.message && romm.state !== "checking"}<span class="small muted">{romm.message}</span>{/if}
      </div>
      {#if romm.checkedAt && romm.state !== "checking"}<span class="small muted when">Checked {ago(romm.checkedAt)}</span>{/if}
    </div>
  {/if}
  <SettingRow controlId="settings-server-address">
    {#snippet caption()}<span>Server address</span>{/snippet}
    <input id="settings-server-address" class="field" type="url" placeholder="https://" aria-label="Server address" bind:value={rommUrl} />
  </SettingRow>
  <SettingRow controlId="settings-username">
    {#snippet caption()}<span>Username</span>{/snippet}
    <input id="settings-username" class="field" type="text" aria-label="Username" bind:value={rommUser} />
  </SettingRow>
  <SettingRow controlId="settings-password">
    {#snippet caption()}<span>Password</span>{/snippet}
    <input id="settings-password" class="field" type="password" placeholder={rommSignedIn ? "Saved · type to replace" : "Password"} aria-label="Password" bind:value={rommPassword} />
  </SettingRow>
  <!-- Signs in with what's typed above (or checks the saved sign-in) and says plainly whether it worked. -->
  <div class="check-row">
    <button class="btn primary" disabled={!!connectionAction || !rommUrl.trim() || (!rommSignedIn && (!rommUser.trim() || !rommPassword))} onclick={connectRomm}>{connectionAction === "connect" ? "Connecting…" : "Connect and verify"}</button>
    {#if rommSignedIn}
      <ConfirmButton label={connectionAction === "disconnect" ? "Disconnecting…" : "Disconnect"} confirmLabel="Disconnect from RomM?" disabled={!!connectionAction} onConfirm={disconnectRomm} />
    {/if}
    {#if rommNote}<span class="small" class:error={!rommNote.ok} class:ok-note={rommNote.ok}>{rommNote.text}</span>{/if}
  </div>
</SettingGroup>
<p class="muted small">Saves and backups stay in your selected local saves folder. While signed in, saves also sync automatically with this RomM server. This connection is shared by games, saves, BIOS and covers.</p>

<style>
  .romm-status {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    margin-bottom: var(--settings-row-gap);
    border-radius: var(--radius-control);
    background: var(--surface);
  }
  .romm-status .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }
  .romm-status .text span {
    overflow-wrap: anywhere;
  }
  .romm-status.error strong {
    color: var(--danger);
  }
  .when {
    flex: none;
    white-space: nowrap;
  }
</style>
