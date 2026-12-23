<script lang="ts">
  // How far something is, as a thin bar. Give it a `label` when nothing beside it says the number.
  let { value, label, tone = "accent", reverse = false }: {
    /** 0 to 1. Null: under way, but nobody knows how far. */
    value: number | null;
    label?: string;
    /** `up`: a save on its way to RomM. `idle`: paused, waiting or failed. */
    tone?: "accent" | "up" | "idle";
    /** Fills from the right. */
    reverse?: boolean;
  } = $props();
  const pct = $derived(value === null ? undefined : Math.round(Math.min(1, Math.max(0, value)) * 100));
</script>

<div class="progress {tone}" class:reverse role="progressbar" aria-label={label} aria-hidden={label ? undefined : true} aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
  <span style:width="{value === null ? 8 : Math.min(1, Math.max(0, value)) * 100}%"></span>
</div>

<style>
  .progress { display: flex; width: 100%; height: 6px; border-radius: 999px; background: color-mix(in srgb, var(--text) 12%, transparent); overflow: hidden; }
  .reverse { justify-content: flex-end; }
  span { height: 100%; border-radius: inherit; background: var(--accent); transition: width 0.25s linear; }
  .up span { background: var(--step-setup); }
  .idle span { background: var(--faint); }
</style>
