import { test as base, expect, type Page } from "@playwright/test";

/** Opens Romora already set up with the sample RomM library (the preview's `?demo`, drawn covers). */
export async function openLibrary(page: Page) {
  await page.goto("/?demo&plainart");
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
}

export const tab = (page: Page, name: "Play" | "Library" | "Store" | "Downloads") =>
  // Downloads also says how many are running ("Downloads, 2 running").
  page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: new RegExp(`^${name === "Play" ? "Home" : name}(,|$)`) });

/**
 * The artwork button of a game card: "Play <name> (right click for options)" for a game on this device,
 * or pass "Download <name>" for one that isn't.
 */
export const art = (page: Page, name: string) => {
  const escaped = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const label = name.startsWith("Download ") ? `^${escaped}$` : `^Play ${escaped} \\(`;
  return page.locator("main").getByRole("button", { name: new RegExp(label) });
};

/** One installed game's card in either the Home shelf or Library grid. */
export const gameCard = (page: Page, name: string) =>
  page.locator("main [data-home-card]").filter({
    has: page.getByRole("button", { name: `Play ${name} (right click for options)`, exact: true }),
  });

/** A tile in the Store: a console folder, or a port's or emulator's tile, by its exact name. */
export const storeTile = (page: Page, name: string) => {
  const exact = new RegExp(`^${name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`);
  return page.locator("main [data-card]").filter({ has: page.locator(".cname, .name", { hasText: exact }) });
};

/** Opens a console's folder in the Store, then one emulator's details; returns its card. */
export async function storeEmulator(page: Page, console: string, emulator: string) {
  await tab(page, "Store").click();
  const back = page.getByRole("button", { name: "Back to the Store" });
  if (await back.isVisible()) await back.click();
  await page.locator("main .folder").filter({ has: page.locator(".cname", { hasText: new RegExp(`^${console}$`) }) }).click();
  await page.locator("main .tile-grid.square").locator(".app-tile").filter({ has: page.locator(".name", { hasText: new RegExp(`^${emulator}$`) }) }).click();
  const info = page.getByRole("dialog", { name: emulator });
  await expect(info).toBeVisible();
  return info;
}

export type Group = "console" | "type" | "state" | "letter" | "played";

export const test = base.extend<{ library: Page; noErrors: void; group: Group | undefined }>({
  /** How the Library groups games; unset keeps the default (console folders). */
  group: [undefined, { option: true }],
  page: async ({ page, group }, use) => {
    if (group)
      await page.addInitScript((g) => {
        const prefs = JSON.parse(localStorage.getItem("romora-prefs") ?? "{}");
        localStorage.setItem("romora-prefs", JSON.stringify({ ...prefs, libraryGroup: g }));
      }, group);
    await use(page);
  },
  // Every test fails on an uncaught error or a console error in the page.
  noErrors: [
    async ({ page }, use) => {
      // Stay offline: pictures from the internet (console art) get a blank image instead.
      const blank = '<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"/>';
      await page.route(/^https?:\/\/(?!localhost[:/])/, (route) =>
        route.fulfill({ status: 200, contentType: "image/svg+xml", body: blank }),
      );
      const errors: string[] = [];
      page.on("pageerror", (e) => errors.push(`uncaught: ${e.message}`));
      page.on("console", (m) => m.type() === "error" && errors.push(`console: ${m.text()}`));
      await use();
      expect(errors, "errors in the page").toEqual([]);
    },
    { auto: true },
  ],
  library: async ({ page }, use) => {
    await openLibrary(page);
    await use(page);
  },
});
/** Replaces navigator.getGamepads with one standard-mapping controller the test presses buttons
 * on, counting how often Romora reads it so a press can wait for Romora to see it. */
export async function plugInPad(page: Page, id: string) {
  await page.addInitScript((padId) => {
    const state = {
      id: padId,
      index: 0,
      connected: true,
      mapping: "standard",
      timestamp: 0,
      axes: [0, 0, 0, 0],
      buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })),
    };
    const w = window as any;
    w.__pad = state;
    w.__padReads = 0;
    Object.defineProperty(navigator, "getGamepads", { configurable: true, value: () => (w.__padReads++, [state, null, null, null]) });
  }, id);
}

/** Presses and releases a controller button, each held until Romora has read the controller,
 * however slowly frames come: no timing to miss, and no auto-repeat from a long hold. */
export async function pressPad(page: Page, button: number) {
  for (const down of [true, false]) {
    const reads = await page.evaluate(
      ([b, d]) => {
        const w = window as any;
        w.__pad.buttons[b] = { pressed: d, touched: d, value: d ? 1 : 0 };
        w.__pad.timestamp = performance.now();
        return w.__padReads as number;
      },
      [button, down] as const,
    );
    await page.waitForFunction((n) => (window as any).__padReads > n, reads);
  }
}

/** Waits until no finite animation or transition is running (looping ones don't count). */
export async function settled(page: Page) {
  await page.waitForFunction(() =>
    document.getAnimations().every((a) => a.playState !== "running" || a.effect?.getComputedTiming().iterations === Infinity),
  );
}

export { expect };


/** Settings choices use buttons in wide controls and a native select in narrow ones. */
export async function choose(page: Page, label: string, option: string) {
  const dropdown = page.getByRole("combobox", { name: label, exact: true });
  if (await dropdown.isVisible()) await dropdown.selectOption({ label: option });
  else await page.getByRole("radiogroup", { name: label, exact: true }).getByRole("radio", { name: option, exact: true }).click();
}
