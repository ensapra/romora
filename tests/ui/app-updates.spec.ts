import { test, expect, tab, storeEmulator, openLibrary } from "./fixtures";

// Newer releases of installed ports and emulators: shown where the player looks, installed on a press.

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    localStorage.setItem("romora-preview-old-apps", "1");
    localStorage.setItem("romora-preview-speed", "50"); // the pretend network, so installs end soon
  });
});

test("an emulator with a newer release says so and updates from its info", async ({ page }) => {
  await openLibrary(page);
  const info = await storeEmulator(page, "PlayStation", "DuckStation");
  await expect(info).toContainText("Installed · v1.2.1");
  await info.getByRole("button", { name: "Update to v1.2.2" }).click();
  await expect(info.getByRole("button", { name: "Update to v1.2.2" })).toHaveCount(0);
  await expect(info).toContainText("Installed · v1.2.2", { timeout: 20_000 });
  await info.getByRole("button", { name: "Back" }).click();
  await expect(page.locator("main .app-tile").filter({ hasText: "DuckStation" }).locator(".tag")).toHaveText("Installed");
});

test("Downloads lists every update and starts them together @phone", async ({ page }) => {
  await openLibrary(page);
  await tab(page, "Downloads").click();
  const list = page.getByRole("list", { name: "Updates" });
  await expect(list.getByRole("listitem")).toHaveCount(2);
  await expect(list).toContainText("v1.2.1 → v1.2.2");
  await list.getByRole("button", { name: "Update mGBA" }).click();
  await expect(list.getByRole("listitem")).toHaveCount(1);
  await list.getByRole("button", { name: "Update DuckStation" }).click();
  await expect(list).toHaveCount(0);
  await expect(page.getByRole("list", { name: "Updates" })).toHaveCount(0, { timeout: 20_000 });
});

test("Update all starts every update", async ({ page }) => {
  await openLibrary(page);
  await tab(page, "Downloads").click();
  await page.getByRole("button", { name: "Update all" }).click();
  await expect(page.getByRole("list", { name: "Updates" })).toHaveCount(0);
  await tab(page, "Library").click();
  await expect(page.locator("main .app-tile .tag", { hasText: "Update" })).toHaveCount(0, { timeout: 20_000 });
});

test("the Store fills in when its catalog arrives after it was opened", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("romora-preview-slow-store", "1"));
  await openLibrary(page);
  await tab(page, "Store").click();
  await expect(page.locator("main .folder").first()).toBeVisible({ timeout: 10_000 });
});

test("a tile shows its update", async ({ page }) => {
  await openLibrary(page);
  await tab(page, "Store").click();
  await page.locator("main .folder").filter({ hasText: "PlayStation" }).first().click();
  await expect(page.locator("main .app-tile").filter({ hasText: "DuckStation" }).locator(".tag")).toHaveText("Update");
});
