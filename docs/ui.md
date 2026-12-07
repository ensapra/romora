# UI building blocks

The frontend uses Svelte components and plain CSS. Start with the shared definitions when adding or changing a control:

- `src/app.css`: theme colors, spacing, radii, typography, global buttons and fields.
- `src/lib/ui/controls.css`: settings rows, segmented choices, switches, compact buttons and dialog content. Imported once by `app.css`, including in the browser preview.
- `src/lib/ui/Toggle.svelte`: switch markup and accessibility; callers own the value and action.
- Other `.svelte` files: screen composition, behavior and styles unique to that component.

Use theme variables instead of literal colors. Reuse the spacing and radius variables for shared controls. Add a shared variant here when multiple screens need it, rather than copying its rules into each screen.

## Buttons and fields

```svelte
<button class="btn primary">Save</button>
<button class="btn ghost compact-btn">Cancel</button>
<input class="field" aria-label="Name" />
<textarea class="field" aria-label="Description"></textarea>
```

Use native button attributes (`disabled`, `type`, `aria-label`, `data-*`) as needed. `compact-btn` is the shared small size, including when rendered by a child component.

## Switches

```svelte
<script lang="ts">
  import Toggle from "$lib/ui/Toggle.svelte";
  let enabled = $state(false);
</script>

<Toggle checked={enabled} onclick={() => (enabled = !enabled)}>
  Enable updates
</Toggle>
```

`Toggle` forwards button attributes and events. It does not update the value itself, so asynchronous settings can keep their existing save/error handling. A switch without visible text must have an `aria-label`. Use `class="compact"` for an indicator inside an existing row.

## Settings and choices

```svelte
<div class="setting-row">
  <span>Artwork shape</span>
  <div class="segmented two" role="radiogroup" aria-label="Artwork shape">
    <button role="radio" aria-checked={shape === "portrait"}
      class:on={shape === "portrait"} onclick={() => (shape = "portrait")}>Portrait</button>
    <button role="radio" aria-checked={shape === "square"}
      class:on={shape === "square"} onclick={() => (shape = "square")}>Square</button>
  </div>
</div>
```

`setting-row` aligns the label with its control, including fields and account values. Set `--control-w` on the containing screen to align all rows; it defaults to `300px`. `segmented` supports `two`, `three`, `four` and `five` column variants, with shared phone sizing. An unqualified group uses four columns on desktop and two on phones.

Use `action-row` to group buttons with consistent wrapping and spacing; add `end` to align them to the end of a form.

## Dialog content

Use `modal-scrim` for the backdrop, `modal dialog-content` for the panel, `kicker` and `lead` for introductory text, and `dialog-actions` for wrapping footer buttons. A ghost action moves to the far edge. Keep focus management, controller handlers and dismissal behavior in the owning component.

Validate shared changes with `npm run check`, `npm run build`, and the relevant Playwright settings, dialog, controller and phone layout tests. Check both themes when changing colors.
