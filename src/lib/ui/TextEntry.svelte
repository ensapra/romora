<script lang="ts">
  // Typing into any text field with a controller: A on the field opens this on-screen keyboard
  // over everything (gamepad.svelte.ts sets `typing.field`). It types straight into the field, so
  // the page sees each change as normal input; Done or Back returns to the field.
  import { onMount } from "svelte";
  import OnScreenKeyboard from "./OnScreenKeyboard.svelte";
  import { openPanel, typing } from "$lib/state/gamepad.svelte";

  let { field }: { field: HTMLInputElement | HTMLTextAreaElement } = $props();

  // svelte-ignore state_referenced_locally
  let value = $state(field.value);
  // svelte-ignore state_referenced_locally
  const label = field.getAttribute("aria-label") || field.labels?.[0]?.textContent?.trim() || field.placeholder || "Text";
  // svelte-ignore state_referenced_locally
  const secret = field.type === "password";

  function set(next: string) {
    value = next;
    field.value = next;
    field.dispatchEvent(new Event("input", { bubbles: true }));
  }
  function done() {
    field.dispatchEvent(new Event("change", { bubbles: true }));
    typing.field = null;
  }

  onMount(() =>
    openPanel({
      first: "[data-osk]",
      onAction: (a) => {
        if (a === "back" || a === "menu") {
          done();
          return true;
        }
        if (a === "options") {
          set(value.slice(0, -1));
          return true;
        }
        // Nothing under the keyboard reacts while typing.
        if (a === "prev" || a === "next" || a === "search") return true;
      },
    }),
  );
</script>

<div class="modal-scrim text-entry-scrim" onclick={done} role="presentation"></div>
<div class="panel modal dialog-content text-entry" data-nav-scope role="dialog" aria-label="Type: {label}">
  <p class="kicker">{label}</p>
  <div class="field preview" aria-live="polite">
    <span class="text">{secret ? "•".repeat(value.length) : value}</span><span class="caret" aria-hidden="true"></span>
  </div>
  <OnScreenKeyboard onKey={(ch) => set(value + ch)} onBackspace={() => set(value.slice(0, -1))} onDone={done} />
</div>

<style>
  .text-entry-scrim { z-index: 40; }
  .text-entry { z-index: 41; width: min(640px, calc(100% - 32px)); }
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
