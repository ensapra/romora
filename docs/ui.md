# UI building blocks

The frontend uses Svelte components and plain CSS. Start with the shared definitions when adding or changing a control:

- `src/app.css`: theme colors, spacing, radii, typography, global buttons and fields.
- `src/lib/ui/controls.css`: settings rows, segmented choices, switches, compact buttons and dialog content. Imported once by `app.css`, including in the browser preview.
- `src/lib/ui/`: shared rows, groups, adaptive choices and switches; callers own values and actions.
- Other `.svelte` files: screen composition, behavior and styles unique to that component.

## Where code goes

| Folder | What lives there | May import |
| --- | --- | --- |
| `lib/ui/` | Building blocks with no app data: `Toggle`, `SettingRow`, `ChoiceControl`, `HintBar`, `Loading`, `GridSkeleton`, `ScrollRow`, `Glyph`, `Logo`, `OnScreenKeyboard`, `TextEntry`, `Toast` | `ui/`, plus `state/` for controller focus and prefs |
| `lib/components/` | One shared component per kind: `GameCard`, `GameGrid`, `AppTile`, `AppRow`, `AppThumb`, `FolderTile`, `FolderHead`, `FolderList`, `PlayOptionRow`, `PlayStatus`, art (`StoreArt`, `RecompArt`, `ConsoleArt`) | `ui/`, `state/`, `api/`, `utils/` |
| `lib/features/<screen>/` | A screen and the parts only it uses: `shell`, `store`, `library`, `play`, `downloads`, `info`, `settings`, `welcome` | anything above, never another feature's internals |
| `lib/state/` | `$state` stores (`*.svelte.ts`): app state, prefs, catalog, gamepad, updater, sync | `api/`, `utils/`, `platform/` |
| `lib/api/` | Backend commands and their types (`api.ts`) and the preview's mock (`mock/`, one file per part) | `utils/`, `platform/` |
| `lib/utils/` | Pure functions with unit tests beside them | `utils/`, `api/` (mostly types) |
| `lib/platform/` | Platform services (window controls, pickers, lifecycle) | `api/` |

Rules:

- Before writing a card, tile, row or dialog, look in `components/` and `ui/`. Extend the shared one with a prop or variant instead of making a copy. Pau's rule: one shared component per kind, no new layouts unless asked.
- When a part in a feature folder starts being used by a second screen, move it to `components/` (or `ui/` if it has no app data).
- Import across folders with `$lib/...`; use `./` only inside the same folder.

Use theme variables instead of literal colors. Reuse the spacing and radius variables for shared controls. Add a shared variant here when multiple screens need it, rather than copying its rules into each screen.

## Tokens and the UI lint

`src/app.css` defines every value a component may use:

- **Text sizes:** `--font-2xs` 0.68, `--font-xs` 0.72, `--font-caption` 0.8, `--font-small` 0.85, `--font-body-sm` 0.9, `--font-body` 1, `--font-lg` 1.1, `--font-xl` 1.2, `--font-title` 1.3rem. Display sizes (1.5rem and up), `em` and `clamp()` are fine.
- **Radii:** `--radius-xs` 6, `--radius-sm` 8, `--radius-control` 10, `--radius-card` 12, `--radius` 14, `--radius-dialog` 20px. Also `0`, `50%` and `999px` (pill).
- **Theme colours:** `--bg`, `--surface`, `--surface-2`, `--line`, `--text`, `--text-2`, `--muted`, `--faint`, `--accent`, `--accent-ink`, `--danger`, `--caution`.
- **Fixed colours:** `--step-rom`, `--step-app`, `--step-setup` (a game's setup steps), `--star`, and over artwork `--media-white`, `--media-black`, `--scrim`, `--scrim-ink`. For see-through, mix a token: `color-mix(in srgb, var(--scrim) 60%, transparent)`.

`npm run lint:ui` (part of `npm test`) fails when a component adds a raw colour, text size or radius. Older one-off values are listed per file in `scripts/ui-lint-baseline.json`; a file's count may only go down. After removing some, run `npm run lint:ui -- --update` so the baseline shrinks with it. Need a new value? Add a token in `app.css` instead.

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

## Settings pages, groups and rows

Use `settings-page` for the page's content column. It owns the maximum width, the label/control split and spacing between groups. `SettingGroup` owns heading and row spacing. Keep related rows inside one group; don't create a section for every individual row.

Use `SettingRow` for labeled fields, choices and account values. It owns the label column and the inset control area, so each screen cannot silently introduce different padding or control heights. Use `controlId` with the matching input `id` to associate the caption with a field; clicking the caption then focuses that field.

```svelte
<script lang="ts">
  import ChoiceControl from "$lib/ui/ChoiceControl.svelte";
  import SettingGroup from "$lib/ui/SettingGroup.svelte";
  import SettingRow from "$lib/ui/SettingRow.svelte";
</script>

<div class="settings-page">
  <SettingGroup heading="Connection">
    <SettingRow controlId="server-address">
      {#snippet caption()}<span>Server address</span>{/snippet}
      <input id="server-address" class="field" type="url" />
    </SettingRow>
    <SettingRow>
      {#snippet caption()}<span>Account</span>{/snippet}
      <span class="setting-value">
        <span>{accountName}</span>
        <button class="btn ghost compact-btn">Sign out</button>
      </span>
    </SettingRow>
  </SettingGroup>
</div>
```

Use `ChoiceControl` inside a row for a small set of named choices. Pass `label`, `options` (`id`, `label`, optional `hint`), `value` and `onchange`. It renders segmented buttons when there is space and a native dropdown when its own container is narrow (300px for up to three choices, 340px for four, and 400px for larger groups). This works in small desktop windows as well as phones. Both views share the same value and callback, so resizing preserves the selection. Avoid handwritten segmented controls and phone-specific abbreviated labels.

```svelte
<SettingRow>
  {#snippet caption()}<span>Theme</span>{/snippet}
  <ChoiceControl label="Theme" options={themes} value={theme} onchange={setTheme} />
</SettingRow>
```

Keyboard arrows and typing use the native select behavior. Controllers can focus dropdowns and use left/right or A to change the value; up/down moves between settings.

`--settings-row-gap`, `--settings-group-gap`, `--settings-control-height` and `--settings-width` in `app.css` define the settings layout. Avoid screen-specific overrides. `Toggle` shares the outer row dimensions while retaining the native switch interaction.

Use `action-row` to group buttons with consistent wrapping and spacing; add `end` to align them to the end of a form.

## Dialog content

Use `modal-scrim` for the backdrop, `modal dialog-content` for the panel, `kicker` and `lead` for introductory text, and `dialog-actions` for wrapping footer buttons. A ghost action moves to the far edge. Start every panel's controller handling with `openPanel()` from `state/gamepad.svelte.ts` (in `onMount`, returning what it returns): it focuses the panel's preferred item once it shows, runs the panel's Back/menu handler before anything under it, and gives focus back when the panel closes. The panel's own dismissal behavior stays in the component.

## Controller navigation

- Spatial moves (`gamepad.svelte.ts`) measure edge to edge: Left/Right stay in their row, Up/Down step to the nearest item of the next row, and the top bar is only reached going Up.
- Focus that disappears (a list re-renders, Play becomes Install) comes back to the same spot on its own; a component never needs to work around a lost focus.
- Mouse-only shortcuts (a card's corner buttons, carousel arrows and dots) take `tabindex="-1"` so the d-pad never stops on them; the same action must be reachable another way (Y for info, Left/Right on the banner).
- A on any text field opens the shared on-screen keyboard (`TextEntry`), unless its panel has its own (Search).

Validate shared changes with `npm run check`, `npm run build`, and the relevant Playwright settings, dialog, controller and phone layout tests. Check both themes when changing colors.
