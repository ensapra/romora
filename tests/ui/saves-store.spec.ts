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

test("Store: ports by game, emulators by console, install and remove @phone", async ({ library: page }) => {
  await tab(page, "Store").click();

  await page.getByRole("radio", { name: "Ports" }).click();
  await expect(storeTile(page, "Star Fox 64")).toBeVisible();
  await expect(storeTile(page, "PlayStation")).toHaveCount(0);
  // A port's own icon sits on its tile when the library has no cover for the game.
  await expect(storeTile(page, "Star Fox 64").locator("img")).toBeVisible();

  await page.getByRole("radio", { name: "Emulators" }).click();
  await expect(storeTile(page, "Star Fox 64")).toHaveCount(0);
  // Greyed out until an emulator for that console is installed.
  await expect(storeTile(page, "Game Boy Advance")).toContainText("1 installed");
  await expect(storeTile(page, "PlayStation")).toContainText("1 installed");

  const mgba = await storeEmulator(page, "Game Boy Advance", "mGBA");
  await mgba.getByRole("button", { name: "Remove" }).click();
  await expect(mgba.getByRole("button", { name: "Install" })).toBeVisible();
  await expect(storeTile(page, "Game Boy Advance")).toContainText("None installed");
  await mgba.getByRole("button", { name: "Install" }).click();
  await expect(mgba).toContainText("Installed", { timeout: 10_000 });
  await mgba.getByRole("button", { name: "Remove" }).click();
  await expect(storeTile(page, "Game Boy Advance")).toContainText("None installed");
  const openSheet = page.getByRole("dialog", { name: "Game Boy Advance emulators" });
  if (await openSheet.isVisible()) await openSheet.getByRole("button", { name: "Close" }).click();
  const removedMgba = await storeEmulator(page, "Game Boy Advance", "mGBA");
  await expect(removedMgba.getByRole("button", { name: "Install" })).toBeVisible();
  await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
  await expect(page.getByRole("dialog")).toBeHidden();
});

test("Store: search finds a port by name and shows it in the Store", async ({ library: page }) => {
  await page.getByRole("button", { name: "Search games, ports and emulators" }).click();
  const search = page.getByRole("dialog", { name: "Search" });
  await search.getByRole("searchbox").fill("starship");
  await search.getByRole("button", { name: /Starship/ }).click();
  await expect(tab(page, "Store")).toHaveAttribute("aria-current", "page");
  await expect(page.locator("main [data-card]")).toHaveCount(1);
  await storeTile(page, "Star Fox 64").click();
  await expect(page.getByRole("dialog", { name: "Ports of Star Fox 64" }).getByRole("heading", { name: "Starship" })).toBeVisible();
  await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();
  // The search shows in the header and clears back to the whole Store.
  await page.getByRole("button", { name: "Clear search" }).click();
  await expect(storeTile(page, "PlayStation")).toBeVisible();
});

test("Store: a file VirusTotal flags installs only after Install anyway is confirmed", async ({ library: page }) => {
  await tab(page, "Store").click();
  await page.getByRole("radio", { name: "Emulators" }).click();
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
