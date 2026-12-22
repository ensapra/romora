<script lang="ts">
  import { onMount } from "svelte";
  import ChoiceControl from "$lib/ui/ChoiceControl.svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import ConfirmButton from "$lib/ui/ConfirmButton.svelte";
  import { api, type SaveChoice, type SetupState } from "$lib/api/api";

  let { setup }: { setup: SetupState } = $props();

  const conversions: { id: SaveChoice; label: string; hint: string }[] = [
    { id: "ask", label: "Ask", hint: "Romora asks before the game starts." },
    { id: "replace", label: "Convert", hint: "Converted, and the old file moves to Backups." },
    { id: "keep", label: "Keep both", hint: "Converted, and the old file stays as its own save." },
    { id: "new_save", label: "New save", hint: "Never converted: the game starts a new save and the old one stays as it is." },
  ];
  let backupsPerSave = $state(10);
  let saveConversion = $state<SaveChoice>("ask");
  /** The save backups on this device, null until counted. */
  let kept = $state<{ files: number; bytes: number } | null>(null);
  let clearing = $state(false);
  let clearNote = $state("");

  function size(n: number) {
    if (n >= 1e9) return `${(n / 1e9).toFixed(1)} GB`;
    if (n >= 1e6) return `${(n / 1e6).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(n / 1e3))} KB`;
  }
  const backupsText = (t: { files: number; bytes: number }) => `${t.files} ${t.files === 1 ? "backup" : "backups"} · ${size(t.bytes)}`;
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
    void count();
  });
</script>

<p class="muted small">Saves and backups are kept in the saves folder selected in Library settings. Sign in under RomM to also upload saves automatically.</p>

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
    <span class="clear-backups">
      {#if kept}<span class="muted small">{kept.files ? backupsText(kept) : "None"}</span>{/if}
      <ConfirmButton label={clearing ? "Clearing…" : "Clear backups"} confirmLabel={kept?.files ? `Delete ${backupsText(kept)}?` : "Clear backups?"} disabled={clearing || kept?.files === 0} onConfirm={clearBackups} />
    </span>
  </SettingRow>
  {#if clearNote}<p class="muted small" role="status">{clearNote}</p>{/if}
</SettingGroup>

<style>
  .clear-backups {
    display: inline-flex;
    align-items: center;
    gap: 10px;
  }
</style>
