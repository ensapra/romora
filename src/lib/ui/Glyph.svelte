<script lang="ts">
  import { family } from "$lib/state/gamepad.svelte";

  type Kind = "confirm" | "back" | "options" | "menu" | "prev" | "next" | "search";
  let { action }: { action: Kind } = $props();

  // Face buttons drawn as a coloured symbol on a neutral disc, like the controllers print them.
  const faces = {
    xbox: {
      confirm: { text: "A", color: "#3ddc84" },
      back: { text: "B", color: "#ff6b6b" },
      options: { text: "Y", color: "#f5c542" },
    },
    switch: {
      confirm: { text: "A", color: "#eceef2" },
      back: { text: "B", color: "#eceef2" },
      options: { text: "X", color: "#eceef2" },
    },
    playstation: {
      confirm: { shape: "cross", color: "#7aa7ff" },
      back: { shape: "circle", color: "#ff6b81" },
      options: { shape: "triangle", color: "#3ddc84" },
    },
  } as const;

  const pills = {
    xbox: { menu: "☰", prev: "LB", next: "RB", search: "VIEW" },
    switch: { menu: "+", prev: "L", next: "R", search: "−" },
    playstation: { menu: "OPTIONS", prev: "L1", next: "R1", search: "CREATE" },
  } as const;

  const fam = $derived(family());
  const face = $derived(action === "confirm" || action === "back" || action === "options" ? faces[fam][action] : null);
  const pill = $derived(action === "menu" || action === "prev" || action === "next" || action === "search" ? pills[fam][action] : "");
</script>

{#if face}
  <svg class="glyph" viewBox="0 0 24 24" aria-hidden="true">
    <circle cx="12" cy="12" r="11" fill="#2a2f3a" />
    {#if "text" in face}
      <text x="12" y="16.5" text-anchor="middle" font-size="12.5" font-weight="700" fill={face.color}>{face.text}</text>
    {:else if face.shape === "cross"}
      <path d="M8 8l8 8M16 8l-8 8" stroke={face.color} stroke-width="2.2" stroke-linecap="round" />
    {:else if face.shape === "circle"}
      <circle cx="12" cy="12" r="4.6" fill="none" stroke={face.color} stroke-width="2.2" />
    {:else}
      <path d="M12 7l5 8.5H7z" fill="none" stroke={face.color} stroke-width="2" stroke-linejoin="round" />
    {/if}
  </svg>
{:else}
  <span class="pill" aria-hidden="true">{pill}</span>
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
    background: #2a2f3a;
    font-size: var(--font-2xs);
    font-weight: 700;
    letter-spacing: 0.02em;
    color: var(--text);
  }
</style>
