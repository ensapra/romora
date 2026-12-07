<script lang="ts">
  import { onMount } from "svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import { api, type SaveTarget, type SetupState } from "$lib/api/api";

  // RomM has its own section for now (Pau 2026-12-07); later it moves to an Addon SDK.
  let { setup }: { setup: SetupState } = $props();

  let rommUrl = $state("");
  let rommUser = $state("");
  let rommPassword = $state("");
  let rommSignedIn = $state(false);
  let rommChecking = $state(false);
  let rommNote = $state<{ ok: boolean; text: string } | null>(null);
  async function connectRomm() {
    rommChecking = true;
    rommNote = null;
    try {
      const r = rommPassword ? await api.rommConnect(rommUrl.trim(), rommUser.trim(), rommPassword) : await api.rommCheck();
      rommNote = { ok: r.ok, text: r.message };
      if (r.ok) {
        rommPassword = "";
        rommSignedIn = true;
      }
    } catch (e) {
      rommNote = { ok: false, text: String(e) };
    } finally {
      rommChecking = false;
    }
  }

  // Saves can sync once RomM is signed in, also when that happened on this page just now.
  const rommAvailable = $derived(setup.saves_sync_supported || rommSignedIn);
  let saveTarget = $state<SaveTarget>("romm");
  $effect.pre(() => {
    saveTarget = setup.saves_sync_supported ? setup.save_target : "folder";
  });
  async function setTarget(t: SaveTarget) {
    if (t === "romm" && !rommAvailable) return;
    const before = saveTarget;
    saveTarget = t;
    try {
      await api.setSaveTarget(t);
    } catch {
      saveTarget = before;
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
    <button class="btn primary" disabled={rommChecking || !rommUrl.trim() || (!rommSignedIn && (!rommUser.trim() || !rommPassword))} onclick={connectRomm}>{rommChecking ? "Connecting…" : "Connect and verify"}</button>
    {#if rommNote}<span class="small" class:error={!rommNote.ok} class:ok-note={rommNote.ok}>{rommNote.text}</span>{/if}
  </div>
</SettingGroup>
<SettingGroup>
  <Toggle checked={saveTarget === "romm"} disabled={!rommAvailable} onclick={() => setTarget(saveTarget === "romm" ? "folder" : "romm")}>
    <span>Sync saves automatically</span>
  </Toggle>
</SettingGroup>
