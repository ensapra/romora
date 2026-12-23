import type { Page } from "@playwright/test";
import { test, expect, openLibrary, tab } from "./fixtures";

// Refresh also reconnects to RomM: the preview's RomM can be made unreachable (src/lib/api/mock).

const DOWN = "romora-preview-romm-down";
const breakRomm = (page: Page, says: string) => page.evaluate(([k, v]) => localStorage.setItem(k, v), [DOWN, says]);
const fixRomm = (page: Page) => page.evaluate((k) => localStorage.removeItem(k), DOWN);
const refresh = (page: Page) => page.getByRole("button", { name: "Refresh library" });
const status = (page: Page) => page.getByRole("button", { name: /^(RomM (not )?connected|Checking RomM)/ });

test("Refresh finds RomM again, and the library that failed without it @phone", async ({ page }) => {
  await page.addInitScript(([k]) => {
    if (!sessionStorage.getItem("started")) localStorage.setItem(k, "Could not reach https://romm.home.lan");
    sessionStorage.setItem("started", "1");
  }, [DOWN]);
  await openLibrary(page);
  await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: "Library" }).click();
  await expect(status(page)).toHaveAccessibleName(/^RomM not connected/);
  await expect(page.getByRole("button", { name: "Try again" })).toBeVisible();

  await fixRomm(page);
  await refresh(page).click();
  await expect(refresh(page)).toHaveAttribute("aria-busy", "true");
  await expect(status(page)).toHaveAccessibleName(/^RomM connected/);
  await expect(page.locator("main .folder").first()).toBeVisible();
  await expect(refresh(page)).toHaveAttribute("aria-busy", "false");
});

test("Refresh while RomM is down keeps the games, says why and leads to signing in", async ({ library: page }) => {
  await expect(status(page)).toHaveAccessibleName(/^RomM connected/);
  await expect(page.locator("main [data-home-card]")).toHaveCount(2);
  await breakRomm(page, "Your RomM sign-in expired. Sign in again.");
  await refresh(page).click();
  await expect(page.getByRole("status")).toContainText("Your RomM sign-in expired");
  await expect(status(page)).toHaveAccessibleName(/^RomM not connected/);
  await expect(page.locator("main [data-home-card]")).toHaveCount(2);

  await page.getByRole("button", { name: "Sign in again", exact: true }).click();
  await expect(page.getByRole("textbox", { name: "Password" })).toBeVisible();
});

test("a Store that can't be read says so and can be tried again", async ({ library: page }) => {
  await page.evaluate(() => localStorage.setItem("romora-preview-store-down", "1"));
  await page.reload();
  await tab(page, "Store").click();
  await expect(page.getByText("The catalog file is damaged")).toBeVisible();
  await page.evaluate(() => localStorage.removeItem("romora-preview-store-down"));
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(page.locator(".store-row").first()).toBeVisible();
});

test("the Store fills in when its catalog arrives after it was opened", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("romora-preview-slow-store", "1"));
  await openLibrary(page);
  await tab(page, "Store").click();
  await expect(page.locator("main .folder").first()).toBeVisible({ timeout: 10_000 });
});
