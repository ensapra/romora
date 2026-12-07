<script lang="ts">
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
  import { api, openUrl } from "$lib/api/api";
  import { whenAgo } from "$lib/utils/format";
  import { addonDo, addons } from "../addons.svelte";

  /** An Addon's own page: what it is, its settings, and a check that they work. */
  let { id }: { id: string } = $props();
  const a = $derived(addons.list?.find((x) => x.id === id) ?? null);

  let checking = $state(false);
  let checkNote = $state<{ ok: boolean; text: string } | null>(null);
  async function checkAddon() {
    checking = true;
    try {
      const r = await api.checkAddon(id);
      checkNote = { ok: r.ok, text: r.message };
    } catch (e) {
      checkNote = { ok: false, text: String(e) };
    } finally {
      checking = false;
    }
  }
</script>

{#if a}
<SettingGroup>
  <p class="muted small addon-status">
    {a.description}
    {#if a.problem}<br /><span class="error">Can't load: {a.problem}</span>
    {:else if a.report.refreshed_at}<br />{a.report.entries ? `${a.report.entries} entries · ` : ""}updated {whenAgo(a.report.refreshed_at)}{#if a.report.offline}{" · offline"}{/if}{/if}
    {#if a.report.error}<br /><span class="error">Refresh failed, using its last list</span>{/if}
  </p>
</SettingGroup>
{#if a.fields.length}
<SettingGroup>
  {#each a.fields as f (f.id)}
    <SettingRow controlId={`addon-field-${a.id}-${f.id}`}>
      {#snippet caption()}<span>{f.label}</span>{/snippet}
      {#if f.kind === "secret"}
        <input id={`addon-field-${a.id}-${f.id}`} class="field" type="password" placeholder={f.set ? "Saved · type to replace" : f.label} aria-label={f.label} onchange={(e) => addonDo(a.id, () => api.setAddonField(a.id, f.id, e.currentTarget.value))} />
      {:else}
        <input id={`addon-field-${a.id}-${f.id}`} class="field" type={f.kind === "url" ? "url" : "text"} value={f.value} placeholder={f.kind === "url" ? "https://" : ""} aria-label={f.label} onchange={(e) => addonDo(a.id, () => api.setAddonField(a.id, f.id, e.currentTarget.value))} />
      {/if}
    </SettingRow>
  {/each}
  <!-- Reads the Addon's list with what's typed above and says plainly whether it worked. -->
  <div class="check-row">
    <button class="btn primary" disabled={checking} onclick={checkAddon}>{checking ? "Checking…" : "Check"}</button>
    {#if checkNote}<span class="small" class:error={!checkNote.ok} class:ok-note={checkNote.ok}>{checkNote.text}</span>{/if}
  </div>
</SettingGroup>
{/if}
{#if a.homepage || addons.error}
<SettingGroup>
  {#if a.homepage}<button class="btn ghost compact-btn" onclick={() => openUrl(a.homepage!)}>Website</button>{/if}
  {#if addons.error}<p class="error small">{addons.error}</p>{/if}
</SettingGroup>
{/if}
{/if}

<style>
  .addon-status { line-height: 1.5; }
</style>
