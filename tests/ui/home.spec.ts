import type { Page } from "@playwright/test";
import { test, expect, openLibrary, tab } from "./fixtures";

const homeCards = (page: Page) => page.locator("main [data-home-card]");
// By the artwork button's label: with options open the cover shows no text.
const cardButton = (page: Page, name: string) =>
  page.locator("main [data-home-card]").filter({ has: page.locator(`[data-card][aria-label*="${name}"]`) });

test("Home contains only installed games in latest-play order without a second library heading @phone", async ({ library: page }) => {
  await expect(tab(page, "Play")).toHaveAttribute("aria-current", "page");
  await expect(homeCards(page)).toHaveCount(2);
  await expect(homeCards(page).nth(0)).toContainText("The Legend of Zelda: The Minish Cap");
  await expect(homeCards(page).nth(1)).toContainText("Pokémon Emerald");
  await expect(page.locator("main")).not.toContainText("Crash Bandicoot");
  await expect(page.locator("main")).not.toContainText("Storage");
  await expect(page.locator("main h2, main h3")).toHaveCount(0);

});

test("focused collection stays side by side on a compact desktop and wide monitor", async ({ library: page }) => {
  for (const viewport of [{ width: 900, height: 860 }, { width: 1920, height: 1080 }]) {
    await page.setViewportSize(viewport);
    const opener = cardButton(page, "Pokémon Emerald").getByRole("button", { name: "Game info" });
    await opener.click();
    const panel = page.getByRole("dialog", { name: "Pokémon Emerald" });
    await expect(panel).toBeVisible();
    await page.waitForTimeout(450);
    const panelBox = await panel.boundingBox();
    const railBox = await homeCards(page).first().boundingBox();
    expect(panelBox && railBox).toBeTruthy();
    if (panelBox && railBox) expect(panelBox.x).toBeGreaterThan(railBox.x + railBox.width);
    await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
    await panel.getByRole("button", { name: "Back to games" }).click();
    await expect(panel).toBeHidden();
  }
});

test("Home options open below the strip of games and restore its position and focus @phone", async ({ library: page }) => {
  const selected = cardButton(page, "Pokémon Emerald");
  const opener = selected.getByRole("button", { name: "Game info" });
  await opener.focus();
  const before = await selected.boundingBox();
  await opener.click();
  const dialog = page.getByRole("dialog", { name: "Pokémon Emerald" });
  await expect(dialog).toBeVisible();
  await expect(page.locator(".home-focused")).toBeVisible();
  await page.waitForTimeout(450); // allow the focus layout transition to settle before measuring.
  const card = await selected.boundingBox();
  const panel = await dialog.boundingBox();
  // Narrow screens: one strip of games on top, options below (bottoms line up). Wider: a column
  // beside the options, every game lined up on the edge next to the panel.
  const narrow = (page.viewportSize()?.width ?? 1280) <= 800;
  const railEdges = await homeCards(page).evaluateAll((els, n) => els.map((el) => Math.round(n ? el.getBoundingClientRect().bottom : el.getBoundingClientRect().right)), narrow);
  expect(before && card && panel).toBeTruthy();
  if (!narrow && before && card) expect(card.width).toBeGreaterThan(before.width);
  if (card && panel) {
    if (narrow) expect(panel.y).toBeGreaterThanOrEqual(card.y + card.height - 1);
    else expect(panel.x).toBeGreaterThan(card.x + card.width);
  }
  expect(new Set(railEdges).size).toBe(1);
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
  await dialog.getByRole("button", { name: "Back to games" }).click();
  await expect(dialog).toBeHidden();
  await expect.poll(async () => {
    const after = await selected.boundingBox();
    return before && after ? Math.abs(after.x - before.x) + Math.abs(after.y - before.y) : Infinity;
  }).toBeLessThan(2);
  await expect(selected.locator("[data-card]")).toBeFocused();
  await expect(page.locator(".home-focused")).toHaveCount(0);

  await opener.click();
  await expect(dialog).toBeVisible();
  const oldArtwork = await dialog.locator(".art img").getAttribute("src");
  const other = cardButton(page, "The Legend of Zelda: The Minish Cap");
  const otherOpener = other.locator("[data-card]");
  await otherOpener.click();
  const otherDialog = page.getByRole("dialog", { name: "The Legend of Zelda: The Minish Cap" });
  await expect(otherDialog).toBeVisible();
  await expect(page.getByRole("dialog", { name: "Pokémon Emerald" })).toHaveCount(0);
  await expect(otherDialog.locator("h2")).toHaveText("The Legend of Zelda: The Minish Cap");
  await expect.poll(async () => otherDialog.locator(".art img").getAttribute("src")).not.toBe(oldArtwork);
});

test("keyboard opens Home options and Escape returns to the focused game @phone", async ({ library: page }) => {
  const selected = cardButton(page, "Pokémon Emerald");
  const opener = selected.getByRole("button", { name: "Game info" });
  await opener.focus();
  await page.keyboard.press("i");
  const dialog = page.getByRole("dialog", { name: "Pokémon Emerald" });
  await expect(dialog).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(selected.locator("[data-card]")).toBeFocused();
});

test("controller opens and closes Home options @phone", async ({ page }) => {
  await page.addInitScript(() => {
    const pad = {
      id: "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)",
      index: 0,
      connected: true,
      mapping: "standard",
      timestamp: 0,
      axes: [0, 0, 0, 0],
      buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })),
    };
    (window as any).__homePad = pad;
    Object.defineProperty(navigator, "getGamepads", { value: () => [pad, null, null, null] });
  });
  await openLibrary(page);
  const press = async (button: number) => {
    await page.evaluate((b) => {
      const pad = (window as any).__homePad;
      pad.buttons[b] = { pressed: true, touched: true, value: 1 };
      pad.timestamp = performance.now();
    }, button);
    await page.waitForTimeout(80);
    await page.evaluate((b) => ((window as any).__homePad.buttons[b] = { pressed: false, touched: false, value: 0 }), button);
    await page.waitForTimeout(60);
  };
  await homeCards(page).first().locator("button").first().focus();
  await press(3); // Y opens options on Xbox.
  const dialog = page.getByRole("dialog", { name: /The Legend of Zelda: The Minish Cap/ });
  await expect(dialog).toBeVisible();
  await page.waitForTimeout(450); // Let the collection settle into its controller rail.
  await press(14); // Left exits the details panel into the game column.
  await expect(homeCards(page).first().locator("[data-card]")).toBeFocused();
  // Down selects the next game in the column; on a phone the games run in a strip, so Right does.
  await press((page.viewportSize()?.width ?? 1280) <= 800 ? 15 : 13);
  await expect(homeCards(page).nth(1).locator("[data-card]")).toBeFocused();
  await press(0); // A opens that game's details while the column stays visible.
  await expect(page.getByRole("dialog", { name: "Pokémon Emerald" })).toBeVisible();
  await press(1); // B closes the panel.
  await expect(page.getByRole("dialog", { name: "Pokémon Emerald" })).toBeHidden();
  await expect(homeCards(page).nth(1).locator("[data-card]")).toBeFocused();
});
