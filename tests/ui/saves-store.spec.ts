import { test, expect, tab, storeEmulator, storeTile } from "./fixtures";

// Settings › Saves and the Store tab (filters, install, remove). Saves themselves live in
// the game's info (library.spec.ts).

test("Settings › Saves: save conflicts keep the newest copy unless the player picks another rule", async ({ library: page }) => {
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Saves", exact: true }).click();
  const policy = page.getByRole("radiogroup", { name: "When a save changed in both places" });
  await expect(policy.getByRole("radio", { name: "Newest" })).toHaveAttribute("aria-checked", "true");
  await policy.getByRole("radio", { name: "Ask me" }).click();
  await expect(policy.getByRole("radio", { name: "Ask me" })).toHaveAttribute("aria-checked", "true");
  await expect(policy.getByRole("radio", { name: "Ask me" })).toHaveAttribute("title", "Keep both and choose in the game's info.");
  await expect(page.getByRole("spinbutton", { name: "Backups per save" })).toHaveValue("5");
});

test("Store: banner, For you and console folders; install and remove @phone", async ({ library: page }) => {
  await tab(page, "Store").click();
  await expect(page.getByRole("region", { name: "New and trending" })).toBeVisible();
  await expect(page.getByRole("region", { name: "For you" })).toBeVisible();
  // For you is ports only; emulators have their own row.
  await expect(page.getByRole("region", { name: "For you" }).locator(".app-tile.square")).toHaveCount(0);
  await expect(page.getByRole("region", { name: "Most useful emulators" }).locator(".app-tile.square")).not.toHaveCount(0);

  // A console folder counts its ports and emulators, and what is installed.
  await expect(storeTile(page, "Nintendo 64")).toContainText("ports");
  await expect(storeTile(page, "Game Boy Advance")).toContainText("1 installed");
  await expect(storeTile(page, "PlayStation")).toContainText("1 installed");
  await storeTile(page, "Nintendo 64").click();
  await expect(storeTile(page, "Starship")).toBeVisible();
  await expect(page.locator("main .tile-grid.square .app-tile")).not.toHaveCount(0);
  await page.getByRole("button", { name: "Back to the Store" }).click();

  const mgba = await storeEmulator(page, "Game Boy Advance", "mGBA");
  const remove = async () => {
    // Asking puts Keep where Remove was, so a double click never removes.
    await mgba.getByRole("button", { name: "Remove", exact: true }).click();
    await expect(mgba.getByRole("button", { name: "Keep" })).toBeVisible();
    await mgba.getByRole("button", { name: "Remove", exact: true }).click();
    await expect(mgba.getByRole("button", { name: "Install mGBA" })).toBeVisible();
  };
  await remove();
  await mgba.getByRole("button", { name: "Install mGBA" }).click();
  await expect(mgba).toContainText("Installed", { timeout: 10_000 });
  await remove();
  await page.getByRole("dialog").getByRole("button", { name: "Back" }).click();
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
  await page.getByRole("dialog").getByRole("button", { name: "Back" }).click();
  // The search shows in the header and clears back to the whole Store.
  await page.getByRole("button", { name: "Clear search" }).click();
  await expect(storeTile(page, "PlayStation")).toBeVisible();
});

test("Store: a file VirusTotal flags installs only after Install anyway is confirmed", async ({ library: page }) => {
  const melon = await storeEmulator(page, "Nintendo DS", "melonDS");
  await expect(melon.getByRole("button", { name: /4 of 70 engines flag it/ })).toBeVisible();
  // The first press only warns; the second installs.
  await melon.getByRole("button", { name: "Install melonDS" }).click();
  await expect(melon.getByText("VirusTotal flags this file")).toBeVisible();
  await expect(melon).not.toContainText("Installed");
  await melon.getByRole("button", { name: "Install anyway" }).click();
  await expect(melon).toContainText("Installed", { timeout: 10_000 });
});
