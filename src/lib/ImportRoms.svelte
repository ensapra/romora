<script lang="ts">
  import { onMount } from "svelte";
  import { api, onRomImportProgress, pickLibraryFolder, pickRomFiles, type ImportCollisionPolicy, type ImportProgress, type RomSelection } from "./api";
  import { consoleName, consoleNames } from "./consoles";

  let { onImported = () => {} }: { onImported?: () => void | Promise<void> } = $props();
  let open = $state(false);
  let selected = $state<RomSelection[]>([]);
  let platform = $state("");
  let collisionPolicy = $state<ImportCollisionPolicy>("skip");
  let progress = $state<ImportProgress | null>(null);
  let activeJobId = $state("");
  let busy = $state(false);
  let error = $state("");
  let filePickerBusy = $state(false);

  const needsConsole = $derived(progress?.phase === "failed" && /console|platform|ambiguous/i.test(progress.error ?? ""));
  const platforms = Object.entries(consoleNames).map(([id, name]) => ({ id, name }));

  onMount(() => onRomImportProgress((next) => {
    if (!activeJobId || next.jobId !== activeJobId) return;
    progress = next;
    busy = next.phase === "scanning" || next.phase === "copying";
    const terminal = next.phase === "finished" || next.phase === "failed" || next.phase === "cancelled";
    if (terminal && next.imported > 0) void onImported();
  }));

  function label(item: RomSelection) {
    if (typeof item === "string") return item.split(/[\\/]/).filter(Boolean).at(-1) ?? item;
    return item.kind === "saf-tree" ? item.label : item.name;
  }

  async function addFiles() {
    filePickerBusy = true;
    error = "";
    try {
      const picked = await pickRomFiles();
      if (picked.length) selected = [...selected, ...picked];
    } catch (e) { error = String(e); }
    finally { filePickerBusy = false; }
  }

  async function addFolder() {
    filePickerBusy = true;
    error = "";
    try {
      const picked = await pickLibraryFolder("Choose a folder of ROMs");
      if (picked) selected = [...selected, picked];
    } catch (e) { error = String(e); }
    finally { filePickerBusy = false; }
  }

  function remove(index: number) {
    selected = selected.filter((_, i) => i !== index);
  }

  function jobId() {
    return globalThis.crypto?.randomUUID?.() ?? `import-${Date.now()}-${Math.random().toString(36).slice(2)}`;
  }

  function byteCount(value: number) {
    if (value < 1024) return `${value} B`;
    const units = ["KB", "MB", "GB"];
    let amount = value / 1024;
    let unit = units[0];
    for (let i = 1; amount >= 1024 && i < units.length; i++) { amount /= 1024; unit = units[i]; }
    return `${amount.toFixed(1)} ${unit}`;
  }

  async function startImport() {
    if (!selected.length || busy) return;
    activeJobId = jobId();
    progress = { jobId: activeJobId, phase: "scanning", current: 0, total: 0, imported: 0, skipped: 0, error: null };
    busy = true;
    error = "";
    try {
      await api.importRoms(selected, platform || null, collisionPolicy, activeJobId);
    } catch (e) {
      busy = false;
      error = String(e);
    }
  }

  async function cancelImport() {
    if (!activeJobId || !busy) return;
    try { await api.cancelImport(activeJobId); }
    catch (e) { error = String(e); }
  }

  function close() {
    if (busy) return;
    open = false;
    error = "";
  }
</script>

<button class="btn primary add-roms" onclick={() => (open = true)}>Add ROMs</button>

{#if open}
  <div class="scrim" onclick={close} role="presentation"></div>
  <div class="dialog" role="dialog" aria-modal="true" aria-label="Add ROMs" data-nav-scope>
    <header><div><h2>Add ROMs</h2><p class="muted">Copy game files into this library. The originals are left where they are.</p></div><button class="btn ghost" disabled={busy} onclick={close} aria-label="Close">×</button></header>
    <div class="picker-actions">
      <button class="btn" disabled={filePickerBusy || busy} onclick={addFiles}>Choose ROM files</button>
      <button class="btn" disabled={filePickerBusy || busy} onclick={addFolder}>Choose folder</button>
    </div>
    {#if selected.length}
      <ul class="selection" aria-label="Selected files and folders">
        {#each selected as item, index (`${index}:${label(item)}`)}
          <li><span>{label(item)}</span><button class="btn ghost" disabled={busy} onclick={() => remove(index)} aria-label="Remove {label(item)}">×</button></li>
        {/each}
      </ul>
    {:else}
      <p class="muted empty">Choose one or more files, or a folder containing games.</p>
    {/if}
    <div class="options">
      <label>Console <span class="muted">(auto detect)</span>
        <select class="field" bind:value={platform} disabled={busy}>
          <option value="">Auto detect</option>
          {#each platforms as item (item.id)}<option value={item.id}>{item.name}</option>{/each}
        </select>
      </label>
      <label>Duplicate files
        <select class="field" bind:value={collisionPolicy} disabled={busy}>
          <option value="skip">Skip duplicates</option>
          <option value="rename">Keep both with a new name</option>
        </select>
      </label>
    </div>
    {#if needsConsole}
      <p class="muted small">Romora couldn't identify the console for these files. Choose it above and try again.</p>
    {/if}
    {#if progress && (busy || progress.phase === "finished" || progress.phase === "failed" || progress.phase === "cancelled")}
      <div class="progress" role="status">
        <strong>{progress.phase === "scanning" ? "Scanning files…" : progress.phase === "copying" ? progress.bytesCopied != null ? `Copying ${byteCount(progress.bytesCopied)}${progress.bytesTotal ? ` of ${byteCount(progress.bytesTotal)}` : ""}…` : `Importing ${progress.current} of ${progress.total}…` : progress.phase === "finished" ? "Import complete" : progress.phase === "cancelled" ? "Import cancelled" : "Import failed"}</strong>
        {#if progress.bytesCopied != null && progress.bytesTotal}<progress max={progress.bytesTotal} value={progress.bytesCopied}></progress>{:else if progress.total > 0}<progress max={progress.total} value={progress.current}></progress>{/if}
        {#if progress.phase === "finished"}<span class="muted small">{progress.imported} added · {progress.skipped} skipped</span>{/if}
        {#if progress.error}<span class="error small">{progress.error}</span>{/if}
      </div>
    {/if}
    {#if error}<p class="error">{error}</p>{/if}
    <footer>
      {#if busy}<button class="btn ghost" onclick={cancelImport}>Cancel import</button>{:else}<span></span>{/if}
      {#if progress?.phase === "finished" || progress?.phase === "cancelled"}
        <button class="btn ghost" onclick={close}>Done</button>
      {:else}
        <button class="btn primary" disabled={!selected.length || busy || filePickerBusy} onclick={startImport}>{busy ? "Importing…" : progress?.phase === "failed" || needsConsole || error ? "Retry import" : "Import selected"}</button>
      {/if}
    </footer>
  </div>
{/if}

<style>
  .add-roms { margin-bottom: 14px; }
  .scrim { position: fixed; inset: 0; z-index: 30; background: rgba(6,7,10,.76); backdrop-filter: blur(5px); }
  .dialog { position: fixed; inset: 0; z-index: 31; margin: auto; width: min(620px, calc(100% - 28px)); max-height: min(760px, calc(100% - 32px)); overflow: auto; display: flex; flex-direction: column; gap: 14px; padding: 22px; border: 1px solid var(--line); border-radius: 16px; background: var(--bg); box-shadow: 0 20px 80px #0008; }
  header, footer { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  h2 { margin: 0; font-size: 1.3rem; }
  header p { margin: 4px 0 0; font-size: .9rem; }
  .picker-actions { display: flex; flex-wrap: wrap; gap: 8px; }
  .selection { list-style: none; display: flex; flex-direction: column; gap: 6px; max-height: 180px; overflow: auto; margin: 0; padding: 0; }
  .selection li { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 6px 8px 6px 12px; background: var(--surface); border-radius: 8px; min-width: 0; }
  .selection li span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .selection .btn { padding: 3px 8px; }
  .options { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  label { display: flex; flex-direction: column; gap: 6px; font-size: .85rem; }
  label .muted { font-size: .78rem; }
  .empty { margin: 0; padding: 20px; border-radius: 10px; background: var(--surface); text-align: center; }
  .progress { display: flex; flex-direction: column; gap: 6px; padding: 12px; border-radius: 10px; background: var(--surface); }
  progress { width: 100%; accent-color: var(--accent); }
  .small { font-size: .82rem; }
  footer { margin-top: auto; padding-top: 4px; }
  @media (max-width: 520px) { .dialog { padding: 16px; } .options { grid-template-columns: 1fr; } }
</style>
