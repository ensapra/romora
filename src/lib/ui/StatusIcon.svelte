<script lang="ts">
  // One status icon with its explanation in a bubble: on hover, on a long press (touch), and
  // while a controller has focus on the row it sits in. A long press never also presses the row.
  import { onMount } from "svelte";
  import { input } from "$lib/input/input.svelte";
  import type { StatusKind } from "$lib/utils/playOptions";

  let { kind, lines }: { kind: StatusKind; /** The explanation, main point first. */ lines: string[] } = $props();

  let el: HTMLSpanElement;
  let open = $state(false);
  let at = $state({ x: 0, y: 0, below: false });
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pressed = false;

  function show() {
    const r = el.getBoundingClientRect();
    // Above the icon, right edges lined up; below it when there's no room above.
    at = { x: window.innerWidth - r.right, y: r.top < 120 ? r.bottom + 6 : window.innerHeight - r.top + 6, below: r.top < 120 };
    open = true;
  }
  function hide() {
    clearTimeout(timer);
    open = false;
  }

  onMount(() => {
    const row = el.closest<HTMLElement>("button, [tabindex]");
    const press = (e: PointerEvent) => {
      if (e.pointerType === "mouse") return;
      pressed = false;
      timer = setTimeout(() => ((pressed = true), show(), (timer = setTimeout(hide, 4000))), 450);
    };
    const release = () => {
      if (!pressed) clearTimeout(timer);
    };
    // After a long press the lift is not a tap on the row.
    const click = (e: Event) => {
      if (!pressed) return;
      e.preventDefault();
      e.stopPropagation();
      pressed = false;
    };
    const menu = (e: Event) => e.preventDefault();
    const focus = () => input.mode !== "pointer" && show();
    const blur = () => queueMicrotask(hide); // Removing a focused row can blur during a render.
    el.addEventListener("pointerdown", press);
    el.addEventListener("pointerup", release);
    el.addEventListener("pointercancel", hide);
    el.addEventListener("click", click);
    el.addEventListener("contextmenu", menu);
    row?.addEventListener("focus", focus);
    row?.addEventListener("blur", blur);
    window.addEventListener("scroll", hide, true);
    return () => {
      clearTimeout(timer);
      el.removeEventListener("pointerdown", press);
      el.removeEventListener("pointerup", release);
      el.removeEventListener("pointercancel", hide);
      el.removeEventListener("click", click);
      el.removeEventListener("contextmenu", menu);
      row?.removeEventListener("focus", focus);
      row?.removeEventListener("blur", blur);
      window.removeEventListener("scroll", hide, true);
    };
  });
</script>

<span
  bind:this={el}
  class="status {kind}"
  role="img"
  aria-label={lines.join(". ")}
  onmouseenter={show}
  onmouseleave={hide}
>
  <svg viewBox="0 0 24 24" aria-hidden="true">
    {#if kind === "ok"}<path d="m4.5 12.5 5 5 10-11" />
    {:else if kind === "install"}<path d="M12 4v10m-4-4 4 4 4-4M5 19h14M4 4l16 16" />
    {:else if kind === "launch"}<path d="M8 5.5v13l10-6.5zM4 4l16 16" />
    {:else if kind === "program"}<path d="M4 5h16v14H4zM4 9h16M7 7h.01" />
    {:else if kind === "save"}<path d="M5 4h11l3 3v13H5zM8 4v5h7V4M9 14l6 5M15 14l-6 5" />
    {:else if kind === "unknown"}<path d="M9 9a3 3 0 1 1 4.2 2.8c-.8.4-1.2 1-1.2 1.9M12 18v.01" />
    {:else}<path d="M7 18h10a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.2 9.1 4.5 4.5 0 0 0 7 18zM4 4l16 16" />{/if}
  </svg>
</span>
{#if open}
  <span class="bubble" class:below={at.below} style:right="{at.x}px" style:top={at.below ? `${at.y}px` : undefined} style:bottom={at.below ? undefined : `${at.y}px`} role="tooltip">
    {#each lines as line, i (i)}<span class:main={i === 0}>{line}</span>{/each}
  </span>
{/if}

<style>
  .status { display: grid; place-items: center; flex: none; padding: 6px; margin: -6px; color: var(--c); cursor: help; touch-action: manipulation; -webkit-touch-callout: none; user-select: none; }
  .status svg { width: 20px; height: 20px; fill: none; stroke: currentColor; stroke-width: 2.6; stroke-linecap: round; stroke-linejoin: round; }
  .ok { --c: var(--step-app); }
  .install, .launch { --c: var(--danger); }
  .program, .save, .unknown, .local { --c: var(--star); }
  .bubble {
    position: fixed;
    z-index: 50;
    max-width: min(320px, calc(100vw - 24px));
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px 12px;
    border-radius: var(--radius-control);
    background: var(--surface-2);
    border: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--font-small);
    font-weight: 400;
    text-align: left;
    white-space: normal;
    pointer-events: none;
  }
  .bubble .main { color: var(--text); font-weight: 600; }
</style>
