<script lang="ts">
  // A small keyboard for typing with a controller: move with the d-pad or stick, A types.
  let {
    onKey,
    onBackspace,
    onDone,
    numeric = false,
  }: { onKey: (ch: string) => void; onBackspace: () => void; onDone: () => void; /** Digits only, for a field that takes a number. */ numeric?: boolean } = $props();

  // Shift swaps in capitals and symbols (passwords, addresses with a path) until pressed again.
  const lower = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm-:."].map((r) => [...r]);
  const upper = ["!@#$%^&*()", "QWERTYUIOP", 'ASDFGHJKL"', "ZXCVBNM_/?"].map((r) => [...r]);
  let shift = $state(false);
  const rows = $derived(numeric ? [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"], [".", "0", "-"]] : shift ? upper : lower);
</script>

<div class="osk" role="group" aria-label="On-screen keyboard">
  {#each rows as row, r (r)}
    <div class="row">
      <!-- Keyed by place, so the key in focus stays focused when Shift changes its letter. -->
      {#each row as ch, i (i)}
        <button type="button" class="key" data-osk data-hint="Type" onclick={() => onKey(ch)}>{ch}</button>
      {/each}
    </div>
  {/each}
  <div class="row">
    {#if !numeric}
    <button type="button" class="key wide" class:on={shift} data-osk onclick={() => (shift = !shift)} aria-label="Shift" aria-pressed={shift}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4 4 12h4.5v7h7v-7H20z" /></svg>
    </button>
    {/if}
    <button type="button" class="key wide" data-osk onclick={onBackspace} aria-label="Delete">
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6h11v12H9l-5-6zM12.5 9.5l5 5M17.5 9.5l-5 5" /></svg>
    </button>
    {#if !numeric}<button type="button" class="key space" data-osk onclick={() => onKey(" ")} aria-label="Space">space</button>{/if}
    <button type="button" class="key wide done" data-osk onclick={onDone}>Done</button>
  </div>
</div>

<style>
  .osk {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px;
    background: var(--bg);
    border-radius: var(--radius);
  }
  .row {
    display: flex;
    gap: 6px;
  }
  .key {
    flex: 1;
    min-width: 0;
    height: 38px;
    border: 0;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    font-weight: 600;
    font-size: var(--font-body-sm);
    transition: background 0.12s, transform 0.08s;
  }
  .key:hover,
  .key:focus-visible {
    background: var(--line);
  }
  .key { --focus-gap: 0px; }
  .key:active {
    transform: scale(0.94);
  }
  .wide {
    flex: 2;
  }
  .key.on {
    background: var(--line);
    color: var(--accent);
  }
  .space {
    flex: 5;
    color: var(--muted);
    font-weight: 500;
  }
  .done {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .done:hover,
  .done:focus-visible {
    background: var(--accent);
    filter: brightness(1.1);
  }
  svg {
    width: 20px;
    height: 20px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linejoin: round;
    stroke-linecap: round;
    vertical-align: middle;
  }
</style>
