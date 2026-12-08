<script lang="ts">
  import { onMount } from "svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import Toggle from "$lib/ui/Toggle.svelte";
  import ConfirmButton from "$lib/ui/ConfirmButton.svelte";
  import { api, pickAddonFile, type AddonListing, type AddonPreview, type AddonView } from "$lib/api/api";
  import { artworkChanged } from "$lib/state/artwork.svelte";
  import { coversChanged } from "$lib/state/coverUrls.svelte";
  import { isAndroid } from "$lib/platform/platform.svelte";
  import { addonDo, addons, hasSettings } from "../addons.svelte";

  /** Opens an Addon's own settings page. */
  let { openPage }: { openPage: (id: string) => void } = $props();

  let addonFrom = $state("");
  let addonPreview = $state<AddonPreview | null>(null);
  let directory = $state<AddonListing[] | null>(null);
  let directoryError = $state("");
  let adding = $state(false);

  /** The one thing worth saying about an Addon in the list, when something is wrong. */
  function addonIssue(a: AddonView): string | null {
    if (a.problem) return "Can't load";
    if (a.fields.some((f) => f.required && !f.set)) return "Needs setting up";
    if (a.report.error) return "Couldn't refresh";
    if (a.update_error) return "Couldn't update";
    return null;
  }
  /** Pictures shown elsewhere come from covers Addons: after one changes, they're asked again. */
  function picturesChanged(a: AddonView) {
    if (!a.capabilities.includes("covers")) return;
    coversChanged();
    void artworkChanged();
  }
  async function chooseAddonFile() {
    await addonDo("preview", async () => {
      const file = await pickAddonFile();
      if (file) {
        addonFrom = file;
        addonPreview = await api.previewAddon(file);
      }
    });
  }
  async function previewAddon(from = addonFrom) {
    addonFrom = from;
    addonPreview = null;
    await addonDo("preview", async () => {
      addonPreview = await api.previewAddon(from.trim());
    });
  }
  async function addFromDirectory(from: string) {
    await addonDo("install", async () => {
      const v = await api.installAddon(from);
      coversChanged();
      // One that needs a key or an account opens on its settings.
      if (v.fields.length) openPage(`addon:${v.id}`);
    });
  }
  async function installAddon() {
    await addonDo("install", () => api.installAddon(addonFrom.trim()));
    coversChanged();
    if (!addons.error) {
      addonPreview = null;
      adding = false;
      addonFrom = "";
    }
  }
  onMount(() => {
    api.addonDirectory().then((d) => (directory = d)).catch((e) => (directoryError = String(e)));
  });
</script>

<SettingGroup>
  <h3 class="section-title">Your Addons
    <button class="title-add" aria-label="Add" aria-expanded={adding} onclick={() => { adding = !adding; addonPreview = null; }}><span class="plus" aria-hidden="true">+</span><span class="label">Add</span></button>
  </h3>
  {#if adding}
    <div class="row compact-row">
      <input class="field" placeholder="owner/repo or addon.json link" aria-label="Addon address" bind:value={addonFrom} onkeydown={(e) => e.key === "Enter" && addonFrom.trim() && previewAddon()} />
      <button class="btn compact-btn" disabled={!addonFrom.trim() || !!addons.busy} onclick={() => previewAddon()}>Check</button>
      {#if !isAndroid()}<button class="btn ghost compact-btn" disabled={!!addons.busy} onclick={chooseAddonFile}>From a file</button>{/if}
    </div>
  {/if}
  {#if addonPreview}
    <div class="addon">
      <span><strong>{addonPreview.name}</strong></span>
      <span class="muted sub">Reads {addonPreview.hosts.join(", ") || "nothing online"}</span>
      {#if "Err" in addonPreview.compatible}
        <p class="error small">{addonPreview.compatible.Err}</p>
      {:else}
        <div class="actions">
          <button class="btn primary compact-btn" disabled={!!addons.busy} onclick={installAddon}>{addonPreview.replaces ? "Replace" : "Add"}</button>
          <button class="btn ghost compact-btn" onclick={() => (addonPreview = null)}>Cancel</button>
        </div>
      {/if}
    </div>
  {/if}
  {#if !addons.list}
    <p class="muted small">{addons.error || "Loading…"}</p>
  {/if}
  {#if addons.error && addons.list}<p class="error small">{addons.error}</p>{/if}
  <!-- One line each: on or off, its settings, remove. Order lives where it matters
       (covers in Appearance; games, ports, emulators and BIOS in Library). -->
  <ul class="addon-list">
    {#each addons.list ?? [] as a (a.id)}
      <li class="addon-line" class:off={!a.enabled}>
        <span class="addon-text">
          <span class="addon-name">{a.name}{#if addonIssue(a)}<span class="error issue">&nbsp;· {addonIssue(a)}</span>{/if}</span>
          {#if a.description}<span class="addon-sub" title={a.description}>{a.description}</span>{/if}
        </span>
        <span class="line-controls">
        {#if hasSettings(a)}
          <button class="btn ghost icon-btn" disabled={!a.enabled} onclick={() => openPage(`addon:${a.id}`)} aria-label="{a.name} settings" title="Settings">
            <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="3" /><path d="m9 3-.5 2-1.6.9-2-.6-3 5.2 1.5 1.5v2L2 15.5l3 5.2 2-.6 1.6.9.5 2h6l.5-2 1.6-.9 2 .6 3-5.2-1.5-1.5v-2L22 10.5l-3-5.2-2 .6-1.6-.9L15 3z" transform="translate(1 0) scale(.92)" /></svg>
          </button>
        {/if}
        <ConfirmButton label="Remove" ariaLabel="Remove {a.name}" disabled={!!addons.busy} onConfirm={() => addonDo(a.id, async () => {
          const out = await api.removeAddon(a.id);
          picturesChanged(a);
          return out;
        })} />
        <Toggle
          checked={a.enabled}
          class="compact"
          aria-label="Use {a.name}"
          onclick={() => addonDo(a.id, async () => {
            const out = await api.setAddonEnabled(a.id, !a.enabled);
            picturesChanged(a);
            return out;
          })}
        />
        </span>
      </li>
    {/each}
  </ul>
</SettingGroup>
<SettingGroup heading="More Addons">
  {#if directory === null}
    <p class="muted small">{directoryError || "Loading…"}</p>
  {:else}
    <ul class="addon-list">
    {#each directory.filter((d) => !addons.list?.some((a) => a.id === d.id)) as d (d.id)}
      <li class="addon-line">
        <span class="addon-text">
          <span class="addon-name">{d.name}{#if d.problem}<span class="error issue"> · Can't add</span>{/if}</span>
          {#if d.problem || d.description}<span class="addon-sub" title={d.problem ?? d.description}>{d.problem ?? d.description}</span>{/if}
        </span>
        <span class="line-controls">{#if !d.problem}<button class="btn compact-btn" disabled={!!addons.busy} onclick={() => addFromDirectory(d.from)}>Add</button>{/if}</span>
      </li>
    {:else}
      <li><span class="muted small">You have every Addon.</span></li>
    {/each}
    </ul>
  {/if}
</SettingGroup>

<style>
  .addon { display: flex; flex-direction: column; gap: 6px; padding: 12px; background: var(--surface); border-radius: var(--radius-control); margin-bottom: 8px; }
  .addon .actions { display: flex; flex-wrap: wrap; gap: 6px; }
  /* Addons are card rows like every other setting: name left, its controls right in the
     shared control width. */
  .addon-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .addon-list li { display: grid; grid-template-columns: minmax(0, 1fr) var(--control-w); align-items: center; gap: 12px; padding: 0 5px 0 14px; min-height: 48px; background: var(--surface); border-radius: var(--radius-control); }
  .line-controls { display: flex; align-items: center; justify-content: flex-end; gap: 6px; }
  .addon-list :global(.toggle.compact) { background: none; padding: 0 9px 0 4px; min-height: 0; }
  .addon-list :global(.toggle:not(.compact)) { background: none; padding: 0; min-height: 0; }
  .addon-name { font-weight: 400; }
  .compact-row { padding: 6px 6px 6px 12px; align-items: center; }
  .compact-row .field { flex: 1; min-width: 0; }
  /* Buttons in a card row stay small so every row is the same height as a switch row. */
  .line-controls :global(.btn) { padding: 5px 10px; min-height: 0; font-size: var(--font-small); }
  /* Name, and a one-line description under it. */
  .addon-text { display: flex; flex-direction: column; min-width: 0; padding: 7px 0; }
  .addon-line .addon-name, .addon-sub { min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .addon-sub { color: var(--muted); font-size: var(--font-small); }
  .addon-line.off .addon-name { color: var(--muted); }
  .addon-line .issue { font-size: var(--font-small); }
  .icon-btn { padding: 6px; display: grid; place-items: center; }
  .icon-btn svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linejoin: round; }
</style>
