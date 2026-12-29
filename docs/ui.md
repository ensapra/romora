# UI building blocks

The frontend uses Svelte components and plain CSS. Start with the shared definitions when adding or changing a control:

- `src/app.css`: theme colors, spacing, radii, typography, global buttons and fields.
- `src/lib/ui/controls.css`: settings rows, segmented choices, switches, compact buttons and dialogs. Imported once by `app.css`, including in the browser preview.
- `src/lib/ui/`: shared rows, groups, adaptive choices and switches; callers own values and actions.
- Other `.svelte` files: screen composition, behavior and styles unique to that component.

## Where code goes

| Folder | What lives there | May import |
| --- | --- | --- |
| `lib/ui/` | Building blocks with no app data: `Icon`, `Section`, `EmptyState`, `Badge`, `ProgressBar`, `ProgressRing`, `Toggle`, `SettingRow`, `ChoiceControl`, `Dialog`, `Loading`, `GridSkeleton`, `ScrollRow`, `HintBar`, `Glyph`, `OnScreenKeyboard`, `TextEntry`, `Toast` | `ui/`, `input/`, plus `state/` for prefs |
| `lib/input/` | Controller and keyboard: moving, focus, hints (below) | `input/`, plus `state/` for prefs |
| `lib/components/` | One shared component per kind: `GameCard`, `GameGrid`, `AppTile`, `AppRow`, `AppThumb`, `FolderTile`, `FolderHead`, `FolderList`, `PlayOptionRow`, `PlayStatus`, `FavouriteButton`, `CardActions`, art (`StoreArt`, `RecompArt`, `ConsoleArt`, `InstallArt`) | `ui/`, `input/`, `state/`, `api/`, `utils/` |
| `lib/features/<screen>/` | A screen and the parts only it uses: `shell`, `store`, `library`, `play`, `downloads`, `info`, `settings`, `welcome` | anything above, never another feature's internals |
| `lib/state/` | `$state` stores (`*.svelte.ts`): app state, prefs, catalog, updater, sync | `api/`, `utils/`, `platform/` |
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

- **Text sizes:** `--font-2xs` 0.68, `--font-xs` 0.72, `--font-caption` 0.8, `--font-small` 0.85, `--font-body-sm` 0.9, `--font-body` 1, `--font-lg` 1.1, `--font-title` 1.3rem. Display sizes (1.5rem and up), `em` and `clamp()` are fine.
- **Radii:** `--radius-xs` 6, `--radius-sm` 8, `--radius-control` 10, `--radius-card` 12, `--radius` 14, `--radius-dialog` 20px. Also `0`, `50%` and `999px` (pill).
- **Theme colours:** `--bg`, `--surface`, `--surface-2`, `--line`, `--text`, `--text-2`, `--muted`, `--faint`, `--accent`, `--accent-ink`, `--danger`.
- **Fixed colours:** `--step-rom`, `--step-app`, `--step-setup` (a game's setup steps), `--star`, and over artwork `--media-white`, `--media-black`, `--scrim`, `--scrim-ink`. For see-through, mix a token: `color-mix(in srgb, var(--scrim) 60%, transparent)`.

`npm run lint:ui` (part of `npm test`) fails when a component adds one of these:

- a raw colour, text size or radius (add a token in `app.css` instead);
- an `<svg>` (add the icon to `lib/ui/icons.ts` and use `Icon`);
- a `role="dialog"` without `use:layer` (use `Dialog`; a full screen uses `use:layer` directly);
- a progress bar of its own (use `ProgressBar` or `ProgressRing`);
- a focus ring of its own;
- a size or date written by hand (use `lib/utils/format.ts`).

Older one-off values are listed per file in `scripts/ui-lint-baseline.json`; a file's count may only go down. After removing some, run `npm run lint:ui -- --update` so the baseline shrinks with it.

## Shared parts

| Use | For |
| --- | --- |
| `Icon name="refresh"` | Every icon. The shapes are in `icons.ts`; size and colour come from the text around it |
| `Section title count` | A heading with its content, and an action beside it |
| `EmptyState` | A screen or list with nothing in it, or that failed to load: what happened, and the button that helps |
| `Badge` | A short label on or beside something |
| `ProgressBar`, `ProgressRing` | A download, an install or a move |
| `FavouriteButton`, `CardActions` | The star, and the buttons that appear on a card |
| `InstallArt` | A port's or emulator's picture with its install progress around it |
| `cardCover()` in `state/cover.svelte.ts` | A game's cover: when to load it, its shape, and what shows when it is missing |
| `utils/format.ts` | Sizes, dates, durations, "3 games" |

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

## Dialogs

Every dialog is a `Dialog` (`lib/ui/Dialog.svelte`): the dimmed backdrop, the panel, its kicker and title, the row of buttons, focus and the controller are all in there. Pass `label`, `onClose` and the content; put the buttons in the `actions` snippet, the main one first (a ghost action moves to the far edge). `closeLabel` is what Back is called in the hints, `first` picks what gets focus, `more` gives the dialog buttons of its own.

```svelte
<Dialog label="Remove app" title="Remove mGBA?" onClose={close} first="[data-primary]">
  <p class="lead">Its games and saves stay.</p>
  {#snippet actions()}
    <button class="btn primary" data-primary onclick={remove}>Remove</button>
    <button class="btn ghost" onclick={close}>Keep it</button>
  {/snippet}
</Dialog>
```

A full screen or a side panel that isn't a centred dialog (Settings, Search, a game's info) uses the same `use:layer` and `use:controls` directly.

What lies over what is never a number in a component: a layer takes `const level = openLevel()` as it is created, draws its scrim at `level` and its panel at `level + 1`, and passes it on with `use:layer={{ level }}`. The last one opened is in front, for the eye and for the controller alike. `Dialog` does this for you.

## Controller and keyboard

Everything is in `lib/input/`. A pad and the keyboard end up as the same few actions (`confirm`, `back`, `options` Y, `secondary` X, the bumpers, triggers, Start, View), so a component never looks at a button.

| File | What it does |
| --- | --- |
| `pads.ts` | Which pad it is, which actions its buttons and sticks mean, how fast a held direction repeats. Pure, unit tested |
| `spatial.ts` | Which item a direction leads to, from rectangles alone. Pure, unit tested |
| `focus.ts` | What can have focus on the page, moving it and scrolling it comfortably into view |
| `memory.ts` | Where focus was: per tab, before a dialog, and when the focused item disappears |
| `layers.ts` | What lies over what: the level each layer gets as it opens, and which one is in front |
| `controls.svelte.ts` | `use:controls`: what the buttons do on a component |
| `hints.svelte.ts` | The hints at the foot of the screen, read from the same place |
| `layer.ts` | `use:layer`: a panel in front takes focus, keeps it and gives it back |
| `input.svelte.ts` | Pointer, keyboard or pad: what was used last, and which pad |
| `copies.ts` | Android sends a controller's buttons as keys too: tells those copies from real keys |
| `haptics.ts` | The short vibration on a press and at the end of a list (off by default) |
| `start.ts` | Reads the pads and keys and calls the rest. Started once by the page |

**Saying what a button does.** Name it where it belongs, once:

```svelte
<button onclick={play} data-hint="Play" use:controls={{ options: { label: "Info", run: openInfo } }}>
```

The press and the hint both come from that line, so the bar can't promise something else. The focused element is asked first, then whatever is around it, then anything in front that claims the button `anywhere`. Without a claim an element does what it is: a button is pressed, a field opens the keyboard (`TextEntry`), a slider, number or dropdown changes with Left/Right. `data-hint` names the press when the words on the button are too long or missing. A claim of `false` claims nothing, for a button that only sometimes applies.

**Moving.** Left/Right stay in their row, Up/Down go to the nearest item of the next row and remember the column. Regions describe what the page looks like:

| Attribute | On |
| --- | --- |
| `data-nav-region` | A part of the page that is left only when it has nothing more that way (a rail, a panel) |
| `data-nav-bar` | The app's bar: entered going Up (Down on phones, where it is at the foot), never sideways, and never where focus starts or comes back to |
| `data-nav-section` | A heading's part of a list: LT/RT jump between these |
| `data-nav-place="name"` | A screen that remembers its focus when left (a tab, a console) |
| `data-nav-box` | The box that counts for a move when the item itself slides or grows |
| `data-nav-skip` | A mouse button the pad skips, because Back, X, Y or another item does the same |

Rules:

- Everything on screen can be reached with the pad alone. `tests/ui/reachable.spec.ts` walks every main screen and fails when a control can't be, so a `data-nav-skip` needs another way to do it.
- A letter is never a shortcut in a layer with a text field (Search): it is typed.
- Focus that disappears (a list re-renders, Play becomes Install) comes back to the same spot on its own; a component never works around a lost focus.
- One focus ring for everything, from `--focus-width`, `--focus-gap` and `--focus-glow` in `app.css`. Components don't draw their own. Write `:focus-visible` as usual: the build (`scripts/lib/focus-shown.mjs`) makes it also match while a controller or the keyboard is in use, which older webviews don't do by themselves after a tap or a click.
- Buttons mean the same everywhere: A does it, B goes back, Y is info or options, X is the second action (Refresh on the tabs), LB/RB switch tabs or sections, LT/RT jump through a long list, Start opens Settings, View opens Search.

Validate shared changes with `npm run check`, `npm run build`, and the relevant Playwright settings, dialog, controller and phone layout tests. Check both themes when changing colors.
