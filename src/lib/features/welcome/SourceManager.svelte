<script lang="ts">
  import { onMount } from "svelte";
  import { api, pickLibraryFolder, type AndroidTreeSelection, type SourceFieldInfo, type SourceInfo, type SourceTypeInfo } from "$lib/api/api";
  import { sourceFieldsValid, sourceLocation } from "$lib/utils/sources";

  let {
    onCount = () => {},
    onChange = () => {},
    allowFolder = true,
  }: {
    onCount?: (count: number) => void;
    onChange?: (sources: SourceInfo[]) => void | Promise<void>;
    allowFolder?: boolean;
  } = $props();
  let sources = $state<SourceInfo[]>([]);
  let types = $state<SourceTypeInfo[]>([]);
  let selectedType = $state("");
  let values = $state<Record<string, string>>({});
  let selections = $state<Record<string, unknown>>({});
  let adding = $state(false);
  let busy = $state(false);
  let error = $state("");

  const descriptor = $derived(types.find((type) => type.id === selectedType));

  function resetValues(type: SourceTypeInfo | undefined) {
    values = Object.fromEntries((type?.fields ?? []).map((field) => [field.id, ""]));
    selections = {};
  }

  async function load() {
    try {
      const [sourceTypes, currentSources] = await Promise.all([api.listSourceTypes(), api.listSources()]);
      types = allowFolder ? sourceTypes : sourceTypes.filter((type) => !type.fields.some((field) => field.kind === "directory"));
      selectedType = selectedType || types[0]?.id || "";
      sources = currentSources;
      resetValues(types.find((type) => type.id === selectedType));
      onCount(sources.length);
    } catch (e) {
      error = String(e);
    }
  }

  onMount(() => { void load(); });

  function selectType(id: string) {
    selectedType = id;
    resetValues(types.find((type) => type.id === id));
    error = "";
  }

  async function selectDirectory(field: SourceFieldInfo) {
    try {
      const picked = await pickLibraryFolder(`Choose ${field.label.toLowerCase()}`);
      if (typeof picked === "string") {
        values[field.id] = picked;
        delete selections[field.id];
      } else if (picked && "kind" in picked && picked.kind === "saf-tree") {
        values[field.id] = picked.label;
        selections[field.id] = picked as AndroidTreeSelection;
      }
    } catch (e) { error = String(e); }
  }

  async function add() {
    if (!descriptor || !sourceFieldsValid(descriptor.fields, values) || busy) return;
    busy = true;
    error = "";
    try {
      const normalized: Record<string, unknown> = Object.fromEntries(
        Object.entries(values).map(([key, value]) => [key, descriptor.fields.find((field) => field.id === key)?.kind === "password" ? value : value.trim()]),
      );
      Object.assign(normalized, selections);
      const created = await api.addSource(selectedType, normalized);
      sources = [...sources, created];
      onCount(sources.length);
      await onChange(sources);
      adding = false;
      resetValues(descriptor);
    } catch (e) {
      error = String(e);
    } finally { busy = false; }
  }

  async function remove(source: SourceInfo) {
    if (busy) return;
    busy = true;
    error = "";
    try {
      await api.removeSource(source.id);
      sources = sources.filter((item) => item.id !== source.id);
      onCount(sources.length);
      await onChange(sources);
    } catch (e) { error = String(e); }
    finally { busy = false; }
  }
</script>

<div class="source-manager">
  {#if sources.length}
    <ul class="sources" aria-label="Library sources">
      {#each sources as source (source.id)}
        <li>
          <span class="status" class:on={source.connected} aria-label={source.connected ? "Connected" : "Disconnected"}></span>
          <div class="source-copy">
            <strong>{source.name}</strong>
            <span class="muted small">{sourceLocation(source)}</span>
            {#if source.error}<span class="error small">{source.error}</span>{/if}
          </div>
          <span class="kind">{source.kind === "romm" ? "RomM" : "Folder"}</span>
          <button class="btn ghost remove" disabled={busy} onclick={() => remove(source)} aria-label="Remove {source.name}">Remove</button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="muted small">No sources added yet.</p>
  {/if}
  <p class="muted small">Removing a source only disconnects it from this library. It never deletes ROM files.</p>

  {#if !adding}
    <button class="btn" onclick={() => { adding = true; error = ""; }}>Add source</button>
  {:else}
    <div class="add-panel">
      <h4>Add a source</h4>
      {#if types.length > 1}
        <label class="field-label">Source type
          <select class="field" value={selectedType} onchange={(event) => selectType(event.currentTarget.value)}>
            {#each types as type (type.id)}<option value={type.id}>{type.label}</option>{/each}
          </select>
        </label>
      {/if}
      {#if descriptor}
        <form onsubmit={(event) => { event.preventDefault(); void add(); }}>
          {#each descriptor.fields as field (field.id)}
            <label class="field-label">{field.label}
              {#if field.kind === "directory"}
                <div class="directory-field">
                  <input class="field" value={values[field.id] ?? ""} placeholder="Choose a folder" readonly aria-required={field.required} />
                  <button type="button" class="btn" onclick={() => selectDirectory(field)}>Browse</button>
                </div>
              {:else}
                <input class="field" type={field.kind === "password" ? "password" : "text"} bind:value={values[field.id]} required={field.required} autocomplete={field.kind === "password" ? "current-password" : "off"} />
              {/if}
            </label>
          {/each}
          {#if error}<p class="error">{error}</p>{/if}
          <div class="action-row end">
            <button type="button" class="btn ghost" disabled={busy} onclick={() => (adding = false)}>Cancel</button>
            <button class="btn primary" disabled={busy || !descriptor || !sourceFieldsValid(descriptor.fields, values)}>{busy ? "Adding…" : "Add source"}</button>
          </div>
        </form>
      {/if}
    </div>
  {/if}
  {#if error && !adding}<p class="error small">{error}</p>{/if}
</div>

<style>
  .source-manager { display: flex; flex-direction: column; gap: 12px; }
  .sources { list-style: none; display: flex; flex-direction: column; gap: 8px; padding: 0; margin: 0; }
  .sources li { display: flex; align-items: center; gap: 10px; padding: 12px; border-radius: var(--radius-control); background: var(--surface); min-width: 0; }
  .status { width: 9px; height: 9px; flex: 0 0 auto; border-radius: 50%; background: #cf6b70; }
  .status.on { background: var(--accent); }
  .source-copy { display: flex; flex: 1; flex-direction: column; gap: 3px; min-width: 0; }
  .source-copy strong { font-size: var(--font-body-sm); }
  .source-copy .small { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .kind { color: var(--muted); font-size: var(--font-caption); }
  .remove { padding: 6px 10px; font-size: var(--font-caption); }
  .add-panel { display: flex; flex-direction: column; gap: 10px; padding: 14px; border: 1px solid var(--line); border-radius: var(--radius-card); }
  h4 { margin: 0; font-size: var(--font-body); }
  form { display: flex; flex-direction: column; gap: 10px; }
  .field-label { display: flex; flex-direction: column; gap: 6px; font-size: var(--font-small); }
  .directory-field { display: flex; gap: 8px; }
  .directory-field .field { flex: 1; min-width: 0; }
  .action-row button:first-child { margin-right: auto; }
  .small { font-size: var(--font-caption); }
  @media (max-width: 520px) { .kind { display: none; } .sources li { flex-wrap: wrap; } }
</style>
