<script lang="ts">
  import { onMount } from "svelte";
  import ChoiceControl from "$lib/ui/ChoiceControl.svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import { api, type ConflictPolicy, type SaveChoice, type SetupState } from "$lib/api/api";

  let { setup }: { setup: SetupState } = $props();

  const policies: { id: ConflictPolicy; label: string; hint: string }[] = [
    { id: "keep_newest", label: "Newest", hint: "Keep whichever save was made last." },
    { id: "keep_local", label: "This device", hint: "Keep this device's save; RomM's goes to a backup." },
    { id: "keep_remote", label: "RomM", hint: "Keep RomM's save; this device's goes to a backup." },
    { id: "ask", label: "Ask me", hint: "Keep both and choose in the game's info." },
  ];
  const conversions: { id: SaveChoice; label: string; hint: string }[] = [
    { id: "ask", label: "Ask", hint: "Romora asks before the game starts." },
    { id: "replace", label: "Convert", hint: "Converted, and the old file moves to Backups." },
    { id: "keep", label: "Keep both", hint: "Converted, and the old file stays as its own save." },
    { id: "new_save", label: "New save", hint: "Never converted: the game starts a new save and the old one stays as it is." },
  ];
  let policy = $state<ConflictPolicy>("keep_newest");
  let saveConversion = $state<SaveChoice>("ask");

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
  const setConversion = (c: SaveChoice) => save(() => saveConversion, (v) => (saveConversion = v), c, api.setSaveConversion);
  const setPolicy = (p: ConflictPolicy) => save(() => policy, (v) => (policy = v), p, api.setConflictPolicy);

  onMount(() => {
    if (!setup.saves_sync_supported) return;
    api
      .syncSettings()
      .then((s) => {
        policy = s.conflict_policy;
        saveConversion = s.save_conversion;
      })
      .catch(() => {});
  });
</script>

<SettingGroup heading="Save behavior">
  <SettingRow>
    {#snippet caption()}<span title="For a save from another emulator that the one starting can't read as it is">Convert saves</span>{/snippet}
    <ChoiceControl label="When a save needs converting" options={conversions} value={saveConversion} onchange={setConversion} />
  </SettingRow>
  <SettingRow>
    {#snippet caption()}<span title="When a save changed here and on RomM since the last sync; the other copy goes to a backup">Save conflicts</span>{/snippet}
    <ChoiceControl label="When a save changed in both places" options={policies} value={policy} onchange={setPolicy} />
  </SettingRow>
</SettingGroup>
