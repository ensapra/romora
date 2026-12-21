<script lang="ts">
  import { onMount } from "svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import ConfirmButton from "$lib/ui/ConfirmButton.svelte";
  import { api, type SetupState } from "$lib/api/api";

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
      const r = signedIn ? await api.rommConnect(rommUrl.trim(), rommUser.trim(), rommPassword) : await api.rommCheck();
      rommNote = { ok: r.ok, text: r.message };
      if (r.ok || signedIn) {
        rommPassword = "";
        rommSignedIn = true;
      }
      if (signedIn) await onConnectionChanged();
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

  onMount(() => {
    api.rommAccount().then((a) => { if (a) { rommUrl = a.url; rommUser = a.username; rommSignedIn = true; } }).catch(() => {});
  });
</script>

<SettingGroup heading="Connection">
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
