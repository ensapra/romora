<script lang="ts">
  // The versions of a port or emulator: what is installed, what is out, and switching between them.
  // On a desktop, a copy the player installed themselves can be used instead.
  import { api, pickFolder, type AppVersion, type StoreItem } from "$lib/api/api";
  import { isAndroid } from "$lib/platform/platform.svelte";
  import { installOver } from "$lib/state/installs.svelte";
  import { lib, loadApps } from "$lib/state/state.svelte";
  import Badge from "$lib/ui/Badge.svelte";
  import Loading from "$lib/ui/Loading.svelte";
  import MoreToggle from "$lib/ui/MoreToggle.svelte";
  import { formatBytes, formatDate } from "$lib/utils/format";
  import { shortVersions } from "$lib/utils/ports";

  let { item, installable }: { item: StoreItem; /** Romora can install it on this device. */ installable: boolean } = $props();

  const app = $derived(lib.apps.find((a) => a.id === item.id));
  const progress = $derived(lib.progress[`app:${item.id}`]);
  let versions = $state<AppVersion[] | null>(null);
  /** The newest stable release (the list is newest first), tagged "Latest". */
  const latestStable = $derived(versions?.findIndex((v) => v.channel === "stable") ?? -1);
  /** The whole list, after "Show more". */
  let allVersions = $state(false);
  let busy = $state<string | null>(null);
  let error = $state("");

  async function refresh() {
    try {
      versions = await api.appVersions(item.id);
    } catch (e) {
      error = String(e);
      versions = [];
    }
  }

  // A finished install shows up in the list.
  $effect(() => {
    void app?.version;
    refresh();
  });

  /** Desktop: a copy the player installed themselves is used where it is, never moved or changed. */
  const canLink = !isAndroid();
  async function useOwnCopy() {
    error = "";
    try {
      const folder = await pickFolder(`Choose the folder ${item.name} is installed in`);
      if (!folder) return;
      busy = "link";
      await api.linkApp(item.id, folder);
      await loadApps();
    } catch (e) {
      error = String(e);
    } finally {
      busy = null;
    }
  }

  async function installVersion(v: AppVersion) {
    try {
      await api.installAppVersion(item.id, v.version);
      await refresh();
    } catch (e) {
      error = String(e);
    }
  }

  async function run(v: AppVersion, what: "install" | "use" | "remove") {
    busy = v.version;
    error = "";
    try {
      if (what === "install") await installOver(item.id, item.name, () => installVersion(v));
      else if (what === "use") await api.useAppVersion(item.id, v.version);
      else await api.removeAppVersion(item.id, v.version);
      await refresh();
    } catch (e) {
      error = String(e);
    } finally {
      busy = null;
    }
  }
</script>

<section class="pane-section" aria-label="Versions">
  <h3 class="section-title">Versions</h3>
  {#if versions === null}
    <Loading />
  {:else}
    <ul class="pane-card versions">
      {#each allVersions ? versions : shortVersions(versions) as v (v.version)}
        <li class:current={v.current}>
          <div class="v-name">
            <span class="v-title"><strong>{v.version}</strong>{#if v.channel !== "stable"}<Badge>{v.channel === "nightly" ? "Nightly" : "Pre-release"}</Badge>{:else if v === versions[latestStable]}<Badge tone="accent">Latest</Badge>{/if}</span>
            <span class="muted small">{[formatDate(v.published), v.size ? formatBytes(v.size) : ""].filter(Boolean).join(" · ")}</span>
          </div>
          {#if v.current}
            <span class="ok small in-use">In use</span>
          {:else if v.installed}
            <button class="btn compact-btn" disabled={busy === v.version} onclick={() => run(v, "use")}>Use</button>
            <button class="btn ghost compact-btn" disabled={busy === v.version} onclick={() => run(v, "remove")} aria-label="Remove {v.version}">Remove</button>
          {:else if installable}
            <button class="btn ghost compact-btn" disabled={busy === v.version} onclick={() => run(v, "install")}>Install</button>
          {/if}
        </li>
      {/each}
    </ul>
    {#if shortVersions(versions).length < versions.length}
      <MoreToggle open={allVersions} hidden={versions.length - shortVersions(versions).length} onToggle={() => (allVersions = !allVersions)} />
    {/if}
  {/if}
  {#if app?.linked}
    <p class="muted small">Romora plays your own copy in {app.path}. It never moves or changes it; installing a version above switches to Romora's.</p>
  {:else if !app && canLink && progress === undefined}
    <button class="pane-more" disabled={busy !== null} onclick={useOwnCopy} title="Romora uses it where it is and finds its saves there">{busy === "link" ? "Checking…" : "Already installed it? Use your copy"}</button>
  {/if}
  {#if error}<p class="error small">{error}</p>{/if}
</section>

<style>
  .in-use { color: var(--accent); font-weight: 600; }
  .versions li { align-items: center; justify-content: flex-start; gap: 8px; }
  .v-name { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .v-name strong { font-size: var(--font-body-sm); overflow-wrap: anywhere; }
  .v-title { display: flex; align-items: center; gap: 8px; min-width: 0; }
  /* Every row's action the same size and in the same place. */
  .compact-btn, .in-use { min-width: 78px; padding: 6px 12px; font-size: var(--font-small); justify-content: center; text-align: center; }
  .versions li > .compact-btn + .compact-btn { margin-left: -2px; }
</style>
