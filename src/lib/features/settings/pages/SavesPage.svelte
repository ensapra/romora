<script lang="ts">
  import { onMount } from "svelte";
  import ChoiceControl from "$lib/ui/ChoiceControl.svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import ConfirmButton from "$lib/ui/ConfirmButton.svelte";
  import { api, type SaveChoice, type SetupState } from "$lib/api/api";
  import { formatBytes, plural } from "$lib/utils/format";

  let { setup }: { setup: SetupState } = $props();

  const conversions: { id: SaveChoice; label: string; hint: string }[] = [
    { id: "ask", label: "Ask", hint: "Romora asks before the game starts." },
    { id: "replace", label: "Convert", hint: "Converted, and the old file moves to Backups." },
    { id: "keep", label: "Keep both", hint: "Converted, and the old file stays as its own save." },
    { id: "new_save", label: "New save", hint: "Never converted: the game starts a new save and the old one stays as it is." },
  ];
  let backupsPerSave = $state(10);
  let saveConversion = $state<SaveChoice>("ask");
  /** Android: looking for new saves without Romora open. */
  let background = $state({ available: false, on: false, instant: false });
  let backgroundError = $state("");
  async function toggle(which: "on" | "instant") {
    background[which] = !background[which];
    backgroundError = "";
    try {
      await (which === "on" ? api.setBackgroundSaves : api.setInstantSaves)(background[which]);
    } catch (e) {
      background[which] = !background[which];
      backgroundError = String(e);
    }
  }
  /** The save backups on this device, null until counted. */
  let kept = $state<{ files: number; bytes: number } | null>(null);
  let clearing = $state(false);
  let clearNote = $state("");

  const backupsText = (t: { files: number; bytes: number }) => `${plural(t.files, "backup")} · ${formatBytes(t.bytes)}`;
  const count = () => api.clearSaveBackups(false).then((t) => (kept = t)).catch(() => {});

  /** Deletes every save backup on this device, after the button's confirmation. */
  async function clearBackups() {
    clearing = true;
    clearNote = "";
    try {
      const gone = await api.clearSaveBackups(true);
      clearNote = gone.files ? `Deleted ${backupsText(gone)}.` : "There were no backups to delete.";
    } catch (e) {
      clearNote = String(e);
    } finally {
      clearing = false;
      await count();
    }
  }

  /** Shows the new value at once and puts the old one back if saving it fails. */
  async function save<T>(get: () => T, put: (v: T) => void, value: T, send: (v: T) => Promise<unknown>) {
    const before = get();
    put(value);
    try {
      await send(value);
    } catch {
      put(before);
    }
  }
  const setBackups = (n: number) => save(() => backupsPerSave, (v) => (backupsPerSave = v), n, api.setBackupsPerSave);
  const setConversion = (c: SaveChoice) => save(() => saveConversion, (v) => (saveConversion = v), c, api.setSaveConversion);

  onMount(() => {
    api
      .syncSettings()
      .then((s) => {
        backupsPerSave = s.backups_per_file;
        saveConversion = s.save_conversion;
      })
      .catch(() => {});
    api.backgroundSaves().then((b) => (background = b)).catch(() => {});
    void count();
  });
</script>

<p class="muted small">Saves and backups are kept in the saves folder selected in Library settings. Sign in under RomM to also upload saves automatically.</p>

{#if background.available}
  <SettingGroup heading="In the background">
    <Toggle checked={background.instant} onclick={() => toggle("instant")}>
      <span>Sync as soon as I close a game<span class="muted sub">Also when you lock the device in it, and when you opened the emulator yourself. Keeps a small notification, and needs Android's "Usage access" to see the game close. Needs RomM</span></span>
    </Toggle>
    <Toggle checked={background.on} onclick={() => toggle("on")}>
      <span>Check for new saves in the background<span class="muted sub">Uploads what you saved in an emulator without opening Romora, about every 15 minutes, less often while the device sleeps. Also after a restart. Needs RomM</span></span>
    </Toggle>
    {#if backgroundError}<p class="error small" role="alert">{backgroundError}</p>{/if}
  </SettingGroup>
{/if}

<SettingGroup heading="Save behavior">
  <SettingRow controlId="settings-backups-per-save">
    {#snippet caption()}<span title="Each save file keeps its own; older ones are deleted from this device only">Backups per save</span>{/snippet}
    <input id="settings-backups-per-save" class="field num" type="number" min="1" max="50" step="1" value={backupsPerSave} aria-label="Backups per save"
      onchange={(e) => setBackups(Math.min(50, Math.max(1, Math.round(Number(e.currentTarget.value) || 10))))} />
  </SettingRow>
  <SettingRow>
    {#snippet caption()}<span title="For a save from another emulator that the one starting can't read as it is">Convert saves</span>{/snippet}
    <ChoiceControl label="When a save needs converting" options={conversions} value={saveConversion} onchange={setConversion} />
  </SettingRow>
  <SettingRow>
    {#snippet caption()}<span title="Older copies Romora kept when a save was replaced. Your saves stay, and RomM keeps its copies.">Backups on this device</span>{/snippet}
    <span class="setting-value">
      <span class:muted={!kept?.files}>{kept ? (kept.files ? backupsText(kept) : "No backups") : ""}</span>
      <ConfirmButton label={clearing ? "Clearing…" : "Clear backups"} confirmLabel={kept?.files ? `Delete ${backupsText(kept)}?` : "Clear backups?"} disabled={clearing || kept?.files === 0} onConfirm={clearBackups} />
    </span>
  </SettingRow>
  {#if clearNote}<p class="muted small" role="status">{clearNote}</p>{/if}
</SettingGroup>
