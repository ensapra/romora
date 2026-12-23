<script lang="ts" module>
  import type { Action } from "$lib/input/pads";

  // The keys that do the same as each button. Buttons without one aren't hinted at on a keyboard.
  export const KEY_NAMES: Partial<Record<Action, string>> = {
    confirm: "Enter", back: "Esc", options: "I", secondary: "X", search: "/", refresh: "F5",
    left: "←", right: "→", up: "↑", down: "↓",
    prev: "Pg Up", next: "Pg Dn", pagePrev: "⇧ Pg Up", pageNext: "⇧ Pg Dn",
  };

  // Face buttons are a coloured symbol on a neutral disc, like the controllers print them.
  const FACES = {
    xbox: {
      confirm: { text: "A", color: "#3ddc84" },
      back: { text: "B", color: "#ff6b6b" },
      options: { text: "Y", color: "#f5c542" },
      secondary: { text: "X", color: "#7aa7ff" },
    },
    switch: {
      confirm: { text: "A", color: "#eceef2" },
      back: { text: "B", color: "#eceef2" },
      options: { text: "X", color: "#eceef2" },
      secondary: { text: "Y", color: "#eceef2" },
    },
    playstation: {
      confirm: { path: "M8 8l8 8M16 8l-8 8", color: "#7aa7ff" },
      back: { path: "M7.4 12a4.6 4.6 0 1 0 9.2 0a4.6 4.6 0 1 0-9.2 0", color: "#ff6b81" },
      options: { path: "M12 7l5 8.5H7z", color: "#3ddc84" },
      secondary: { path: "M8 8h8v8H8z", color: "#f08bd0" },
    },
  } as const;

  const PILLS = {
    xbox: { menu: "☰", prev: "LB", next: "RB", search: "VIEW", pagePrev: "LT", pageNext: "RT", notice: "RS" },
    switch: { menu: "+", prev: "L", next: "R", search: "−", pagePrev: "ZL", pageNext: "ZR", notice: "RS" },
    playstation: { menu: "OPTIONS", prev: "L1", next: "R1", search: "CREATE", pagePrev: "L2", pageNext: "R2", notice: "R3" },
  } as const;

  const ARROWS: Partial<Record<Action, string>> = { left: "◀", right: "▶", up: "▲", down: "▼" };
</script>

<script lang="ts">
  // One button of the controller in use, or its key on a keyboard.
  import { family, input } from "$lib/input/input.svelte";

  let { action }: { action: Action } = $props();

  const face = $derived(action in FACES.xbox ? FACES[family()][action as keyof typeof FACES.xbox] : null);
  const pill = $derived(input.mode === "keyboard" ? KEY_NAMES[action] : (ARROWS[action] ?? PILLS[family()][action as keyof typeof PILLS.xbox]));
</script>

{#if face && input.mode !== "keyboard"}
  <svg class="glyph" viewBox="0 0 24 24" aria-hidden="true">
    <circle cx="12" cy="12" r="11" fill="var(--pad-key)" />
    {#if "text" in face}
      <text x="12" y="16.5" text-anchor="middle" font-size="12.5" font-weight="700" fill={face.color}>{face.text}</text>
    {:else}
      <path d={face.path} fill="none" stroke={face.color} stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round" />
    {/if}
  </svg>
{:else}
  <span class="pill" class:arrow={action in ARROWS} aria-hidden="true">{pill}</span>
{/if}

<style>
  .glyph {
    width: 22px;
    height: 22px;
    flex: none;
    font-family: Inter, "Segoe UI", system-ui, sans-serif;
  }
  .pill {
    display: inline-grid;
    place-items: center;
    min-width: 28px;
    height: 20px;
    padding: 0 6px;
    border-radius: var(--radius-xs);
    background: var(--pad-key);
    font-size: var(--font-2xs);
    font-weight: 700;
    letter-spacing: 0.02em;
    color: var(--media-white);
  }
  .arrow { min-width: 20px; padding: 0 4px; }
</style>
