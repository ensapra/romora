import type { Page } from "@playwright/test";
import { test, expect, openLibrary, plugInPad, pressPad, settled, tab } from "./fixtures";

const homeCards = (page: Page) => page.locator("main [data-home-card]");
// By the artwork button's label: with options open the cover shows no text.
const cardButton = (page: Page, name: string) =>
  page.locator("main [data-home-card]").filter({ has: page.locator(`[data-card][aria-label*="${name}"]`) });

test("Home contains only installed games in latest-play order without a second library heading @phone", async ({ library: page }) => {
  await expect(tab(page, "Play")).toHaveAttribute("aria-current", "page");
  await expect(homeCards(page)).toHaveCount(2);
  await expect(homeCards(page).nth(0).locator("[data-card]")).toHaveAttribute("aria-label", /The Legend of Zelda: The Minish Cap/);
  await expect(homeCards(page).nth(1).locator("[data-card]")).toHaveAttribute("aria-label", /Pokémon Emerald/);
  await expect(page.locator("main")).not.toContainText("Crash Bandicoot");
  await expect(page.locator("main")).not.toContainText("Storage");
  await expect(page.locator("main h2, main h3")).toHaveCount(0);

});

test("Home selects games across one cover shelf and keeps the existing navigation @phone", async ({ library: page }) => {
  const first = homeCards(page).nth(0);
  const second = homeCards(page).nth(1);
  await first.locator("[data-card]").focus();
  await expect(page.locator("main h1")).toHaveText("The Legend of Zelda: The Minish Cap");
  await page.keyboard.press("ArrowRight");
  await expect(second.locator("[data-card]")).toBeFocused();
  await expect(second).toHaveClass(/selected/);
  await expect(page.locator("main h1")).toHaveText("Pokémon Emerald");
  const a = await first.boundingBox(), b = await second.boundingBox();
  expect(a && b && b.x > a.x).toBeTruthy();
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
  await expect(page.locator("main")).not.toContainText("Installed");
  await expect(page.locator("main .dots")).toHaveCount(0);
  await page.getByRole("button", { name: "Game options", exact: true }).click();
  await expect(page.getByRole("dialog", { name: "Pokémon Emerald" })).toBeVisible();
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
  // Adaptive widths settle after the artwork loads; opening options must preserve
  // that loaded layout rather than the placeholder's initial aspect ratio.
  await expect.poll(() => homeCards(page).evaluateAll((cards) => cards.every((card) => {
    const image = card.querySelector("img");
    return image?.complete && image.naturalWidth > 0;
  }))).toBe(true);
  await settled(page);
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
  const other = cardButton(page, "The Legend of Zelda: The Minish Cap");
  const otherOpener = other.locator("[data-card]");
  await otherOpener.click();
  const otherDialog = page.getByRole("dialog", { name: "The Legend of Zelda: The Minish Cap" });
  await expect(otherDialog).toBeVisible();
  await expect(page.getByRole("dialog", { name: "Pokémon Emerald" })).toHaveCount(0);
  await expect(otherDialog.locator("h2")).toHaveText("The Legend of Zelda: The Minish Cap");
  // The opened game is the selected card in the rail (the info window has no picture of its own).
  await expect(other).toHaveClass(/selected/);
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
  await plugInPad(page, "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)");
  await openLibrary(page);
  const press = (button: number) => pressPad(page, button);
  await homeCards(page).first().locator("button").first().focus();
  await press(3); // Y opens options on Xbox.
  const dialog = page.getByRole("dialog", { name: /The Legend of Zelda: The Minish Cap/ });
  await expect(dialog).toBeVisible();
  await settled(page); // Let the collection settle into its controller rail.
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

test("Home fills the viewport without vertical scrolling at every window size @phone", async ({ library: page }) => {
  // Even the largest cover preference must fit short windows and phone landscape.
  await page.evaluate(() => {
    const prefs = JSON.parse(localStorage.getItem("romora-prefs") ?? "{}");
    localStorage.setItem("romora-prefs", JSON.stringify({ ...prefs, coverSize: 10 }));
  });
  await page.reload();
  for (const viewport of [
    { width: 1920, height: 1080 }, { width: 1280, height: 720 },
    { width: 900, height: 500 }, { width: 393, height: 727 }, { width: 740, height: 360 },
  ]) {
    await page.setViewportSize(viewport);
    await expect(page.getByRole("button", { name: "▶ Play", exact: true })).toBeInViewport();
    await expect.poll(() => page.evaluate(() => ({
      x: document.documentElement.scrollWidth - document.documentElement.clientWidth,
      y: document.documentElement.scrollHeight - document.documentElement.clientHeight,
    }))).toEqual({ x: 0, y: 0 });
    const bounds = await page.locator(".home-screen").boundingBox();
    expect(bounds?.width).toBe(viewport.width);
    await page.mouse.wheel(0, 800);
    expect(await page.evaluate(() => window.scrollY)).toBe(0);
  }
  await tab(page, "Library").click();
  await expect(page.locator(".home-screen")).toHaveCount(0);
  expect(await page.locator("body").evaluate((el) => getComputedStyle(el).overflowY)).not.toBe("hidden");
});

test("Home selection respects reduced motion @phone", async ({ library: page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  for (const index of [0, 1]) {
    const card = homeCards(page).nth(index);
    await card.locator("[data-card]").focus();
    const cover = card.locator("img");
    await expect(cover).toBeVisible();
    expect(await cover.evaluate((el) => getComputedStyle(el).animationName)).toBe("none");
    await settled(page);
  }
});
