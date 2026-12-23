<script lang="ts">
  // The list of Settings' sections: beside the open one, or on a phone a screen of its own.
  import { inApp } from "$lib/api/api";
  import { updates } from "$lib/state/updater.svelte";
  import Icon from "$lib/ui/Icon.svelte";

  let { pages, current, onOpen, onClose, el = $bindable() }: {
    pages: { id: string; label: string; group: string }[];
    current: string;
    onOpen: (id: string) => void;
    onClose: () => void;
    el?: HTMLElement;
  } = $props();
  const groups = $derived([...new Set(pages.map((p) => p.group))]);
  const version = $derived(updates.current || (inApp ? "…" : "preview"));
</script>

<nav class="side" data-nav-region bind:this={el} aria-label="Settings sections">
  <header>
    <h2>Settings</h2>
    <button class="btn ghost phone-only" onclick={onClose} data-nav-skip>Done</button>
  </header>
  <div class="pages">
    {#each groups as group (group)}
      <div class="group" role="group" aria-label={group}>
        {#each pages.filter((p) => p.group === group) as p (p.id)}
          <button class="page" data-hint="Open" class:on={current === p.id} aria-current={current === p.id ? "page" : undefined} onclick={() => onOpen(p.id)}>
            {p.label}<span class="phone-only"><Icon name="right" /></span>
          </button>
        {/each}
      </div>
    {/each}
  </div>
  <span class="version muted">Romora {version}</span>
</nav>

<style>
  .side { display: flex; flex-direction: column; gap: 18px; padding: 22px 14px; border-right: 1px solid var(--line); overflow-y: auto; }
  header { display: flex; justify-content: space-between; align-items: center; gap: 12px; padding: 0 12px; }
  h2 { margin: 0; font-size: var(--font-title); }
  .phone-only { display: none; }
  .pages, .group { display: flex; flex-direction: column; gap: 2px; }
  /* The Addons' own pages sit after a divider, with no heading. */
  .group + .group { border-top: 1px solid var(--line); margin-top: 10px; padding-top: 10px; }
  .page { border: 0; background: transparent; text-align: left; padding: 10px 12px; border-radius: var(--radius-control); font-weight: 500; color: var(--muted); transition: background 0.15s, color 0.15s; }
  .page:hover { color: var(--text); }
  .page.on { background: var(--surface); color: var(--text); }
  .version { margin-top: auto; padding: 0 12px; font-size: var(--font-caption); }
  /* Phones: big rows, grouped like the sidebar. */
  @media (max-width: 600px) {
    .side { border-right: 0; padding: 14px 16px calc(24px + var(--safe-bottom)); gap: 14px; }
    header { padding: 0 2px; }
    .phone-only { display: inline-flex; }
    .page .phone-only { color: var(--muted); }
    .pages { gap: 18px; }
    .group { gap: 0; background: var(--surface); border-radius: var(--radius-card); overflow: hidden; }
    .group + .group { border-top: 0; margin-top: 0; padding-top: 0; }
    .page { display: flex; justify-content: space-between; align-items: center; min-height: 52px; padding: 0 16px; border-radius: 0; color: var(--text); --focus-gap: -3px; }
    .page + .page { border-top: 1px solid var(--line); }
    .page.on { background: transparent; }
    .version { margin-top: 4px; padding: 0 2px; }
  }
</style>
