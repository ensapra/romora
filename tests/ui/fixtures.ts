import { test as base, expect, type Page } from "@playwright/test";

/** Opens Romora already set up with the sample RomM library (the preview's `?demo`, drawn covers). */
export async function openLibrary(page: Page) {
  await page.goto("/?demo&plainart");
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
}

export const tab = (page: Page, name: "Play" | "Library" | "Saves" | "Store" | "Downloads") =>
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

/** A console (emulators) or game (ports) tile in the Store, not the console chips above them. */
export const storeTile = (page: Page, name: string) =>
  page.locator("main [data-card]").filter({ has: page.locator(".cname", { hasText: new RegExp(`^${name}$`) }) });

/** Opens a console's emulator sheet in the Store and returns one emulator's card in it. */
export async function storeEmulator(page: Page, console: string, emulator: string) {
  await tab(page, "Store").click();
  await page.getByRole("radio", { name: "Emulators" }).click();
  await storeTile(page, console).click();
  const sheet = page.getByRole("dialog", { name: `${console} emulators` });
  await expect(sheet).toBeVisible();
  return sheet.locator("article").filter({ has: page.getByRole("heading", { name: emulator, exact: true }) });
}

export type Group = "console" | "none" | "state" | "letter" | "played";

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
export { expect };
