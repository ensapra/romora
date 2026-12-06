import { test, expect, tab, storeEmulator, storeTile } from "./fixtures";

// Saves tab (sync, conflicts, backups) and Store tab (filters, install, remove).

test("Saves: lists saves and backups, Sync now reports back", async ({ library: page }) => {
  await tab(page, "Saves").click();
  const main = page.locator("main");
  await expect(main.getByRole("button", { name: /Pokémon Emerald.*Pokémon Emerald\.sav/ })).toBeVisible();
  await expect(main.getByRole("heading", { name: "Backups" })).toBeVisible();
  const sync = main.getByRole("button", { name: "Sync now" });
  await sync.click();
  await expect(main.getByRole("button", { name: "Syncing…" })).toBeDisabled();
  await expect(sync).toBeEnabled({ timeout: 5_000 });
  await expect(main.getByRole("heading", { name: "Needs your choice" })).toHaveCount(0);
});

test("Saves: with “Ask me” a conflict waits for a choice and is settled", async ({ library: page }) => {
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Saves", exact: true }).click();
  const policy = page.getByRole("radiogroup", { name: "When a save changed on both sides" });
  await expect(policy.getByRole("radio", { name: "Newest" })).toHaveAttribute("aria-checked", "true");
  await policy.getByRole("radio", { name: "Ask me" }).click();
  await expect(page.getByText("Leave both and ask in the Saves tab.", { exact: false })).toBeVisible();
  await page.getByRole("button", { name: "Done" }).click();

  await tab(page, "Saves").click();
  await page.getByRole("button", { name: "Sync now" }).click();
  await expect(page.getByRole("heading", { name: "Needs your choice" })).toBeVisible();
  await expect(page.getByText("Mario Kart 64.eep changed on this device and on RomM")).toBeVisible();
  await page.getByRole("button", { name: /Keep RomM's/ }).click();
  await expect(page.getByText("Mario Kart 64.eep changed on this device and on RomM")).toBeHidden({ timeout: 5_000 });
});

test("Saves: a backup can be restored", async ({ library: page }) => {
  await tab(page, "Saves").click();
  const row = page.locator("main .row").filter({ hasText: "Chrono Trigger.srm" });
  await row.getByRole("button", { name: "Restore" }).click();
  await expect(row.getByRole("button", { name: "Restoring…" })).toBeVisible();
  await expect(row.getByRole("button", { name: "Restore" })).toBeEnabled({ timeout: 5_000 });
});

test("Store: banner, For you and console folders; install and remove @phone", async ({ library: page }) => {
  await tab(page, "Store").click();
  await expect(page.getByRole("region", { name: "New and trending" })).toBeVisible();
  await expect(page.getByRole("region", { name: "For you" })).toBeVisible();

  // A console folder counts its ports and emulators, and what is installed.
  await expect(storeTile(page, "Nintendo 64")).toContainText("ports");
  await expect(storeTile(page, "Game Boy Advance")).toContainText("1 installed");
  await expect(storeTile(page, "PlayStation")).toContainText("1 installed");
  await storeTile(page, "Nintendo 64").click();
  await expect(storeTile(page, "Starship")).toBeVisible();
  await expect(page.locator("main .tile-grid.square .app-tile")).not.toHaveCount(0);
  await page.getByRole("button", { name: "Back to the Store" }).click();

  const mgba = await storeEmulator(page, "Game Boy Advance", "mGBA");
  await mgba.getByRole("button", { name: "Remove" }).click();
  await expect(mgba.getByRole("button", { name: "Install" })).toBeVisible();
  await mgba.getByRole("button", { name: "Install" }).click();
  await expect(mgba).toContainText("Installed", { timeout: 10_000 });
  await mgba.getByRole("button", { name: "Remove" }).click();
  await expect(mgba.getByRole("button", { name: "Install" })).toBeVisible();
  await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
  await expect(page.getByRole("dialog")).toBeHidden();
  await page.getByRole("button", { name: "Back to the Store" }).click();
  await expect(storeTile(page, "Game Boy Advance")).not.toContainText("installed");
});

test("Store: search finds a port by name and shows it in the Store", async ({ library: page }) => {
  await page.getByRole("button", { name: "Search games, ports and emulators" }).click();
  const search = page.getByRole("dialog", { name: "Search" });
  await search.getByRole("searchbox").fill("starship");
  await search.getByRole("button", { name: /Starship/ }).click();
  await expect(tab(page, "Store")).toHaveAttribute("aria-current", "page");
  await expect(page.locator("main [data-card]")).toHaveCount(1);
  await storeTile(page, "Starship").click();
  await expect(page.getByRole("dialog", { name: "Starship" }).getByRole("heading", { name: "Starship" }).first()).toBeVisible();
  await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
  // The search shows in the header and clears back to the whole Store.
  await page.getByRole("button", { name: "Clear search" }).click();
  await expect(storeTile(page, "PlayStation")).toBeVisible();
});

test("Store: a file VirusTotal flags installs only after Install anyway is confirmed", async ({ library: page }) => {
  const melon = await storeEmulator(page, "Nintendo DS", "melonDS");
  await melon.hover();
  await expect(melon.getByRole("button", { name: /VirusTotal: 4 of 70 engines flag it/ })).toBeVisible();
  await expect(melon.getByRole("button", { name: "Install", exact: true })).toHaveCount(0);
  await melon.getByRole("button", { name: "Install anyway" }).click();
  await melon.getByRole("button", { name: "Don't install" }).click();
  await melon.getByRole("button", { name: "Install anyway" }).click();
  await melon.getByRole("button", { name: "Yes, install" }).click();
  await expect(melon).toContainText("Installed", { timeout: 10_000 });
});
