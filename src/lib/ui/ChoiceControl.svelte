<script lang="ts" generics="T extends string">
  type Option = { id: T; label: string; hint?: string };
  let { label, options, value, onchange }: {
    label: string;
    options: readonly Option[];
    value: T;
    onchange: (value: T) => void;
  } = $props();

  function select(event: Event) {
    const option = options.find((option) => option.id === (event.currentTarget as HTMLSelectElement).value);
    if (option) onchange(option.id);
  }
</script>

<div class="choice-control" style:--choice-count={options.length}>
  <div class="segmented choice-buttons" class:four={options.length === 4} class:many={options.length > 4} role="radiogroup" aria-label={label}>
    {#each options as option (option.id)}
      <button type="button" role="radio" aria-checked={value === option.id} class:on={value === option.id}
        title={option.hint} onclick={() => onchange(option.id)}>{option.label}</button>
    {/each}
  </div>
  <select class="choice-select" class:four={options.length === 4} class:many={options.length > 4} aria-label={label} {value} title={options.find((option) => option.id === value)?.hint} onchange={select}>
    {#each options as option (option.id)}
      <option value={option.id}>{option.label}</option>
    {/each}
  </select>
</div>
