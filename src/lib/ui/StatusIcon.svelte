<script lang="ts">
  // One status icon with its explanation in a bubble: on hover, on a long press (touch), and
  // while a controller has focus on the row it sits in. A long press never also presses the row.
  import { onMount } from "svelte";
  import { input } from "$lib/input/input.svelte";
  import type { StatusKind } from "$lib/utils/playOptions";
  import Icon from "./Icon.svelte";
  import type { IconName } from "./icons";

  const DRAWN: Partial<Record<StatusKind, IconName>> = { ok: "check", install: "noInstall", launch: "noStart", program: "program", save: "noSaves", unknown: "question" };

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
  <Icon name={DRAWN[kind] ?? "noSync"} size="20px" weight={2.6} />
</span>
{#if open}
  <span class="bubble" class:below={at.below} style:right="{at.x}px" style:top={at.below ? `${at.y}px` : undefined} style:bottom={at.below ? undefined : `${at.y}px`} role="tooltip">
    {#each lines as line, i (i)}<span class:main={i === 0}>{line}</span>{/each}
  </span>
{/if}

<style>
  .status { display: grid; place-items: center; flex: none; padding: 6px; margin: -6px; color: var(--c); cursor: help; touch-action: manipulation; -webkit-touch-callout: none; user-select: none; }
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
