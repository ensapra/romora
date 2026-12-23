// What the bar at the foot of the screen says: what each button does right now, asked from the
// same place a press is (controls.svelte.ts).
import { resolve, takesText } from "./controls.svelte";
import { sections } from "./focus";
import { input } from "./input.svelte";
import type { Action } from "./pads";

export interface Hint {
  buttons: Action[];
  label: string;
}

// In reading order: what the focused thing does first, moving around the app last. Buttons that do
// the same two ways share one hint.
const ORDER: Action[][] = [["confirm"], ["left", "right"], ["options"], ["secondary"], ["notice"], ["pagePrev", "pageNext"], ["prev", "next"], ["back"], ["search"], ["menu"]];

export const hints = $state({ list: [] as Hint[] });

export function refreshHints() {
  const next: Hint[] = [];
  // Their keys are letters.
  const typed = input.mode === "keyboard" && takesText();
  for (const buttons of ORDER) {
    if (typed && (buttons[0] === "options" || buttons[0] === "secondary")) continue;
    const label = resolve(buttons[0])?.label ?? (buttons[0] === "pagePrev" && sections().length > 1 ? "Jump" : undefined);
    if (label) next.push({ buttons, label });
  }
  if (!next.some((h) => h.buttons[0] === "notice")) {
    // A pop-up with something to answer is one button away from anywhere.
    const button = document.querySelector<HTMLElement>("[data-nav-notices] .actions button");
    if (button && !button.contains(document.activeElement)) next.splice(-1, 0, { buttons: ["notice"], label: button.textContent!.trim() });
  }
  if (JSON.stringify(next) !== JSON.stringify(hints.list)) hints.list = next;
}
