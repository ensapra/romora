<script lang="ts">
  // Typing into any text field with a controller: A on the field opens this on-screen keyboard
  // over everything (input/controls.svelte.ts sets `typing.field`). It types straight into the field, so
  // the page sees each change as normal input; Done or Back returns to the field.
  import OnScreenKeyboard from "./OnScreenKeyboard.svelte";
  import Dialog from "./Dialog.svelte";
  import { typing } from "$lib/input/input.svelte";

  let { field }: { field: HTMLInputElement | HTMLTextAreaElement } = $props();

  // svelte-ignore state_referenced_locally
  let value = $state(field.value);
  // svelte-ignore state_referenced_locally
  const label = field.getAttribute("aria-label") || field.labels?.[0]?.textContent?.trim() || field.placeholder || "Text";
  // svelte-ignore state_referenced_locally
  const secret = field.type === "password";
  // svelte-ignore state_referenced_locally
  const numeric = field.type === "number" || field.inputMode === "numeric";

  function set(next: string) {
    value = next;
    field.value = next;
    field.dispatchEvent(new Event("input", { bubbles: true }));
  }
  function done() {
    field.dispatchEvent(new Event("change", { bubbles: true }));
    typing.field = null;
  }
  const erase = () => set(value.slice(0, -1));
</script>

<Dialog
  class="text-entry"
  label="Type: {label}"
  kicker={label}
  closeLabel="Done"
  onClose={done}
  first="[data-osk]"
  level={40}
  more={{ options: { label: "Delete", run: erase }, secondary: { label: "Space", run: () => set(value + " ") }, menu: { label: "Done", run: done } }}
>
  <div class="field preview" aria-live="polite">
    <span class="text">{secret ? "•".repeat(value.length) : value}</span><span class="caret" aria-hidden="true"></span>
  </div>
  <OnScreenKeyboard onKey={(ch) => set(value + ch)} onBackspace={erase} onDone={done} {numeric} />
</Dialog>

<style>
  :global(.modal.text-entry) { width: min(640px, calc(100% - 32px)); }
  .preview {
    display: flex;
    align-items: center;
    min-height: 44px;
    overflow: hidden;
    white-space: pre;
  }
  .text { overflow: hidden; text-overflow: ellipsis; }
  .caret {
    flex: none;
    width: 2px;
    height: 1.2em;
    margin-left: 1px;
    background: var(--accent);
    animation: blink 1s steps(1) infinite;
  }
  @keyframes blink { 50% { opacity: 0; } }
</style>
