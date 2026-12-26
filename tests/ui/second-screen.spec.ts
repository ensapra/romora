import type { Page } from "@playwright/test";
import { test, expect, choose } from "./fixtures";

// Handhelds with two screens (the AYN Thor): what Romora sends to the screen with the game art.
// The screens themselves are Android's side (src-tauri/android/SecondScreen.kt).

test.use({ userAgent: "Mozilla/5.0 (Linux; Android 13; AYN Thor) AppleWebKit/537.36 Chrome/130 Mobile Safari/537.36", viewport: { width: 620, height: 540 } });

const shown = (page: Page) => page.evaluate(() => (window as any).__gameArt?.title as string | undefined);
const open = async (page: Page, query: string) => {
  await page.goto(`/?demo&plainart${query}`);
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
};
async function appearance(page: Page) {
  await page.getByRole("button", { name: "Settings" }).click();
  const section = page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Appearance", exact: true });
  await section.click();
}

test("the other screen follows the game in focus, then the one that is open", async ({ page }) => {
  await open(page, "&twoscreens");
  await expect.poll(() => shown(page)).toBe("The Legend of Zelda: The Minish Cap");
  const emerald = page.locator("main [data-home-card]").nth(1);
  await emerald.locator("[data-card]").focus();
  await expect.poll(() => shown(page)).toBe("Pokémon Emerald");
  await page.locator("main [data-home-card]").nth(0).locator("[data-card]").focus();
  await expect.poll(() => shown(page)).toBe("The Legend of Zelda: The Minish Cap");
  await emerald.getByRole("button", { name: "Game info" }).click();
  await expect(page.getByRole("dialog", { name: "Pokémon Emerald" })).toBeVisible();
  await expect.poll(() => shown(page)).toBe("Pokémon Emerald");
});

test("the player picks the screen for the art, or uses one screen", async ({ page }) => {
  await open(page, "&twoscreens");
  await expect.poll(() => shown(page)).toBe("The Legend of Zelda: The Minish Cap");
  await appearance(page);
  await choose(page, "Game art and games on", "Off");
  await page.evaluate(() => delete (window as any).__gameArt);
  await page.getByRole("button", { name: "Done" }).click();
  await page.locator("main [data-home-card]").nth(1).locator("[data-card]").focus();
  await page.waitForTimeout(800);
  expect(await shown(page)).toBeUndefined();
});

test("nothing changes on a device with one screen", async ({ page }) => {
  await open(page, "");
  await appearance(page);
  await expect(page.getByRole("combobox", { name: "Theme", exact: true })).toBeVisible();
  await expect(page.getByText("Two screens")).toHaveCount(0);
  expect(await shown(page)).toBeUndefined();
});
