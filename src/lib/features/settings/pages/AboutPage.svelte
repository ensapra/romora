<script lang="ts">
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import Logo from "$lib/ui/Logo.svelte";
  import { inApp } from "$lib/api/api";
  import { updates } from "$lib/state/updater.svelte";
  import { ICON_CREDIT } from "$lib/utils/consoles";

  const version = $derived(updates.current || (inApp ? "…" : "preview"));

  async function openLink(url: string) {
    if (!inApp) return void window.open(url, "_blank", "noopener");
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  }
</script>

<SettingGroup>
  <div class="about">
    <Logo full class="about-logo" />
    <p class="muted">A lightweight, controller-first launcher for your games, PC ports and emulators.</p>
  </div>
  <div class="row"><span>Version</span><span class="muted">{version}</span></div>
  <div class="row"><span>License</span><span class="muted">MIT</span></div>
  <div class="row">
    <span>Console pictures</span>
    <button class="linkish muted" onclick={() => openLink(ICON_CREDIT.url)}>{ICON_CREDIT.name} · {ICON_CREDIT.license}</button>
  </div>
  <div class="links">
    <button class="btn" onclick={() => openLink("https://github.com/ensapra/romora")}>Source on GitHub</button>
    <button class="btn ghost" onclick={() => openLink("https://github.com/ensapra/romora/releases")}>Release notes</button>
  </div>
</SettingGroup>

<style>
  .about {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-bottom: 6px;
  }
  .about :global(.about-logo) {
    height: 30px;
    align-self: flex-start;
  }
  .about p {
    margin: 0;
  }
  .links {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
</style>
