<script lang="ts">
  // A destructive button that asks by itself: the first tap turns it red, the second does it.
  // It calms down again after a few seconds or when focus leaves it.
  let { label, confirmLabel = `${label}?`, disabled = false, onConfirm, ariaLabel }: { label: string; confirmLabel?: string; disabled?: boolean; onConfirm: () => void; ariaLabel?: string } = $props();
  let armed = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  function tap() {
    clearTimeout(timer);
    if (armed) {
      armed = false;
      onConfirm();
      return;
    }
    armed = true;
    timer = setTimeout(() => (armed = false), 4000);
  }
</script>

<button class="btn ghost compact-btn confirm-btn" class:armed {disabled} aria-label={armed ? confirmLabel : (ariaLabel ?? label)} onclick={tap} onblur={() => (armed = false)}>
  {armed ? confirmLabel : label}
</button>

<style>
  .confirm-btn.armed { background: var(--danger); border-color: var(--danger); color: var(--media-white); }
</style>
