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
  // To the eye it is a small check; its word is there for a screen reader and the mouse.
  const tile = page.locator("main").getByRole("button", { name: /DuckStation.*Installed/ });
  await expect(tile.getByTitle("Installed", { exact: true }).locator("svg")).toBeVisible();
  expect((await tile.getByTitle("Installed", { exact: true }).boundingBox())!.width).toBeLessThan(28);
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

test("Update all asks about each copy from elsewhere in turn @phone", async ({ page }, info) => {
  test.skip(info.project.name !== "phone", "Android only");
  await page.addInitScript(() => localStorage.setItem("romora-preview-foreign-apps", "1"));
  await openLibrary(page);
  await tab(page, "Downloads").click();
  const list = page.getByRole("list", { name: "Updates" });
  await expect(list.getByRole("listitem")).toHaveCount(2);
  await page.getByRole("button", { name: "Update all" }).click();
  const ask = page.getByRole("dialog", { name: /^Uninstall your copy of/ });
  const first = (await ask.getAttribute("aria-label"))!;
  await ask.getByRole("button", { name: "Keep my copy" }).click();
  await expect(ask).not.toHaveAttribute("aria-label", first);
  page.once("dialog", (d) => d.accept());
  await ask.getByRole("button", { name: "Uninstall", exact: true }).click();
  await expect(ask).toHaveCount(0);
  // The one kept can still be updated later; the other is Romora's now, at the new version.
  await expect(list.getByRole("listitem")).toHaveCount(1);
  await expect(page.locator("main").getByText("Emulator · v1.2.2").first()).toBeVisible();
  await expect(page.getByRole("status").filter({ hasText: /could not/i })).toHaveCount(0);
});

test("with save sync off, a download signed with another key asks before it replaces the copy here @phone", async ({ page }, info) => {
  test.skip(info.project.name !== "phone", "Android only");
  await page.addInitScript(() => localStorage.setItem("romora-preview-foreign-apps", "1"));
  await openLibrary(page);
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Store", exact: true }).click();
  const sync = page.getByRole("switch", { name: /^Sync saves of Android apps/ });
  await sync.click();
  await expect(sync).not.toBeChecked();
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await tab(page, "Downloads").click();
  const list = page.getByRole("list", { name: "Updates" });
  const ask = page.getByRole("dialog", { name: "Uninstall your copy of mGBA first?" });
  // It downloads first: only then can the signatures be compared.
  await list.getByRole("button", { name: "Update mGBA" }).click();
  await expect(ask).toContainText("signed with different keys", { timeout: 20_000 });
  await expect(ask).not.toContainText("with save sync");
  await ask.getByRole("button", { name: "Keep my copy" }).click();
  await expect(ask).toHaveCount(0);
  await expect(page.locator("main")).toContainText("is signed with a different key");
  // Retry asks again; once the copy is gone the same download is installed.
  await page.locator("main .row").filter({ hasText: "is signed with a different key" }).getByRole("button", { name: "Retry" }).click();
  page.once("dialog", (d) => d.accept());
  await ask.getByRole("button", { name: "Uninstall", exact: true }).click();
  await expect(ask).toHaveCount(0);
  await expect(page.locator("main").getByText("Emulator · v1.2.2").first()).toBeVisible({ timeout: 20_000 });
  await expect(page.locator("main")).not.toContainText("is signed with a different key");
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
