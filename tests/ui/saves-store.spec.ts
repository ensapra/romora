import { test, expect, tab } from "./fixtures";

// Saves tab (sync, conflicts, backups) and Store tab (filters, install, remove).

test("Saves: lists saves and backups, Sync now reports back", async ({ library: page }) => {
  await tab(page, "Saves").click();
  const main = page.locator("main");
  await expect(main.getByRole("button", { name: /Pixel Harbor.*Pixel Harbor\.srm/ })).toBeVisible();
  await expect(main.getByRole("heading", { name: "Backups" })).toBeVisible();
  const sync = main.getByRole("button", { name: "Sync now" });
  await sync.click();
  await expect(main.getByRole("button", { name: "Syncing…" })).toBeDisabled();
  await expect(sync).toBeEnabled({ timeout: 5_000 });
  await expect(main.getByRole("heading", { name: "Needs your choice" })).toHaveCount(0);
});

test("Saves: with “Ask me” a conflict waits for a choice and is settled", async ({ library: page }) => {
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Saves" }).click();
  const policy = page.getByRole("radiogroup", { name: "When a save changed on both sides" });
  await expect(policy.getByRole("radio", { name: "Newest" })).toHaveAttribute("aria-checked", "true");
  await policy.getByRole("radio", { name: "Ask me" }).click();
  await expect(page.getByText("Leave both and ask in the Saves tab.", { exact: false })).toBeVisible();
  await page.getByRole("button", { name: "Done" }).click();

  await tab(page, "Saves").click();
  await page.getByRole("button", { name: "Sync now" }).click();
  await expect(page.getByRole("heading", { name: "Needs your choice" })).toBeVisible();
  await expect(page.getByText("Neon Rally 64.eep changed on this device and on RomM")).toBeVisible();
  await page.getByRole("button", { name: /Keep RomM's/ }).click();
  await expect(page.getByText("Neon Rally 64.eep changed on this device and on RomM")).toBeHidden({ timeout: 5_000 });
});

test("Saves: a backup can be restored", async ({ library: page }) => {
  await tab(page, "Saves").click();
  const row = page.locator("main .row").filter({ hasText: "Orbit Runners.srm" });
  await row.getByRole("button", { name: "Restore" }).click();
  await expect(row.getByRole("button", { name: "Restoring…" })).toBeVisible();
  await expect(row.getByRole("button", { name: "Restore" })).toBeEnabled({ timeout: 5_000 });
});

test("Store: filters by kind and console, installs and removes @phone", async ({ library: page }) => {
  await tab(page, "Store").click();
  const main = page.locator("main");
  const item = (name: string) => main.locator("article").filter({ has: page.getByRole("heading", { name, exact: true }) });

  await page.getByRole("radio", { name: "Recomps" }).click();
  await expect(item("Zelda 64: Recompiled")).toBeVisible();
  await expect(item("DuckStation")).toHaveCount(0);

  await page.getByRole("radio", { name: "Emulators" }).click();
  await expect(item("Zelda 64: Recompiled")).toHaveCount(0);
  await page.getByRole("navigation", { name: "Consoles" }).getByRole("button", { name: "Game Boy Advance" }).click();
  await expect(item("mGBA")).toBeVisible();

  await item("mGBA").getByRole("button", { name: "Install" }).click();
  await expect(item("mGBA")).toContainText("Installed", { timeout: 10_000 });

  // Remove asks once more before it removes.
  await item("mGBA").getByRole("button", { name: "Remove" }).click();
  await item("mGBA").getByRole("button", { name: "Remove" }).click();
  await expect(item("mGBA").getByRole("button", { name: "Install" })).toBeVisible();
});

test("Store: search finds recomps and emulators by name", async ({ library: page }) => {
  await tab(page, "Store").click();
  await page.getByPlaceholder("Search recomps and emulators").fill("starship");
  await expect(page.locator("main article")).toHaveCount(1);
  await expect(page.locator("main article")).toContainText("Star Fox 64");
});
