import { test, expect, tab, art, storeEmulator } from "./fixtures";

// Library, downloads with the way-to-play picker, game info and playing.

test("opens on Play with only the games on this device @phone", async ({ library: page }) => {
  await expect(tab(page, "Play")).toHaveAttribute("aria-current", "page");
  await expect(art(page, "Pixel Harbor")).toBeVisible();
  await expect(art(page, "Ember Knight")).toBeVisible();
  await expect(page.locator("main").getByText("Crystal Depths")).toHaveCount(0);
});

test("download asks how to play, then stops at a missing BIOS with what to do", async ({ library: page }) => {
  await tab(page, "Library").click();
  await page.getByTitle("Download Crystal Depths").click();

  const picker = page.getByRole("dialog", { name: "How to play Crystal Depths" });
  await expect(picker).toBeVisible();
  const duck = picker.getByRole("radio", { name: /DuckStation/ });
  await expect(duck).toHaveAttribute("aria-checked", "true");
  await expect(duck).toContainText("Recommended");
  await expect(duck).toContainText("Installed");
  await picker.getByRole("button", { name: "Download game", exact: true }).click();
  await expect(picker).toBeHidden();
  await expect(page.getByTitle("Cancel download")).toBeVisible();

  // The preview has no PlayStation BIOS: setup stops and says which files and where.
  const bios = page.getByRole("dialog", { name: "BIOS needed for Crystal Depths" });
  await expect(bios).toBeVisible({ timeout: 25_000 });
  await expect(bios).toContainText("scph1001.bin");
  await bios.getByRole("button", { name: "Check again" }).click();
  await expect(bios).toBeVisible();
  await bios.getByRole("button", { name: "Close" }).click();
  await expect(bios).toBeHidden();
  // The game itself is on this device, marked with what's missing; that badge reopens the help.
  await tab(page, "Play").click();
  const card = page.locator("main .card").filter({ hasText: "Crystal Depths" });
  await expect(card).toContainText("BIOS needed");
  await card.getByText("What's missing?").click();
  await expect(bios).toBeVisible();
});

test("a game set up with its way to play starts with one click", async ({ library: page }) => {
  await tab(page, "Library").click();
  await page.getByTitle("Download Neon Rally 64").click();
  const picker = page.getByRole("dialog", { name: "How to play Neon Rally 64" });
  await expect(picker.getByRole("radio", { name: /ares/ })).toHaveAttribute("aria-checked", "true");
  await picker.getByRole("button", { name: "Download game + ares" }).click();
  await expect(art(page, "Neon Rally 64")).toBeVisible({ timeout: 25_000 });
  await art(page, "Neon Rally 64").click();
  await expect(page.getByRole("status")).toContainText("Neon Rally 64");
  await expect(page.getByRole("status")).toContainText("with ares", { timeout: 5_000 });
});

test("clicking a game that isn't set up yet opens its options instead of playing", async ({ library: page }) => {
  await art(page, "Pixel Harbor").click();
  await expect(page.getByRole("dialog", { name: "Pixel Harbor" })).toBeVisible();
  await expect(page.getByRole("status")).toHaveCount(0);
});

test("choosing a way to play that isn't installed downloads both", async ({ library: page }) => {
  await tab(page, "Library").click();
  await page.getByTitle("Download Neon Rally 64").click();
  const picker = page.getByRole("dialog", { name: "How to play Neon Rally 64" });
  await expect(picker.getByRole("radio", { name: /ares/ })).toHaveAttribute("aria-checked", "true");
  await picker.getByRole("button", { name: "Download game + ares" }).click();
  await expect(picker).toBeHidden();
  // ares installs alongside the game.
  const ares = await storeEmulator(page, "Nintendo 64", "ares");
  await expect(ares).toContainText("Installed", { timeout: 15_000 });
});

test("cancelling the picker downloads nothing", async ({ library: page }) => {
  await tab(page, "Library").click();
  await page.getByTitle("Download Moonlit Garden").click();
  await page.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(page.getByTitle("Cancel download")).toHaveCount(0);
  await expect(page.getByTitle("Download Moonlit Garden")).toBeVisible();
});

test("a running download can be cancelled from its card", async ({ library: page }) => {
  await tab(page, "Library").click();
  await page.getByTitle("Download Iron Lanterns").click();
  await page.getByRole("dialog").getByRole("button", { name: "Download game", exact: true }).click();
  await page.getByTitle("Cancel download").click();
  await expect(page.getByTitle("Cancel download")).toHaveCount(0);
  await expect(page.getByTitle("Download Iron Lanterns")).toBeVisible();
});

test("game info shows details and plays the game until it closes", async ({ library: page }) => {
  const game = page.locator("main .card").filter({ hasText: "Pixel Harbor" });
  await game.getByRole("button", { name: "Game info" }).click();

  const info = page.getByRole("dialog", { name: "Pixel Harbor" });
  await expect(info).toBeVisible();
  await expect(info.getByText("Played", { exact: true })).toBeVisible();
  await expect(info.getByRole("region", { name: "Ways to play" }).getByText("mGBA")).toBeVisible();
  await info.getByRole("button", { name: "Play", exact: true }).click();
  await expect(info).toBeHidden();

  const status = page.getByRole("status");
  await expect(status).toContainText("Pixel Harbor");
  await expect(status).toContainText("Playing Pixel Harbor with mGBA", { timeout: 5_000 });
  // The mock game closes after a few seconds; saves sync and the banner goes away.
  await expect(status).toBeHidden({ timeout: 15_000 });
});

test("remove from device asks first, then greys the game out", async ({ library: page }) => {
  await tab(page, "Library").click();
  const game = page.locator("main .card").filter({ hasText: "Ember Knight" });
  await game.getByRole("button", { name: "Remove from this device" }).click();
  await game.getByRole("button", { name: "Keep" }).click();
  await expect(art(page, "Ember Knight")).toBeVisible();
  await game.getByRole("button", { name: "Remove from this device" }).click();
  await game.getByRole("button", { name: "Remove", exact: true }).click();
  await expect(page.getByTitle("Download Ember Knight")).toBeVisible();
});

test("global search finds a game from any tab and opens its info", async ({ library: page }) => {
  await tab(page, "Saves").click();
  await page.keyboard.press("Control+k");
  const search = page.getByRole("dialog", { name: "Search" });
  await expect(search).toBeVisible();
  await search.getByRole("searchbox").fill("neon raly"); // one typo is forgiven
  await search.getByRole("button", { name: /Neon Rally 64/ }).click();
  await expect(page.getByRole("dialog", { name: "Neon Rally 64" })).toBeVisible();
});

test("global search by console name, closed with Esc", async ({ library: page }) => {
  await page.getByRole("button", { name: "Search games, ports and emulators" }).click();
  const search = page.getByRole("dialog", { name: "Search" });
  await search.getByRole("searchbox").fill("ps1");
  await expect(search.getByRole("button", { name: /Crystal Depths/ })).toBeVisible();
  await expect(search.getByRole("button", { name: /Pixel Harbor/ })).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(search).toBeHidden();
});

test("a favourite ranks first, votes are kept, and Use picks the way to play", async ({ library: page }) => {
  const openInfo = async () => {
    await page.locator("main .card").filter({ hasText: "Pixel Harbor" }).getByRole("button", { name: "Game info" }).click();
    const ways = page.getByRole("dialog", { name: "Pixel Harbor" }).getByRole("region", { name: "Ways to play" });
    await expect(ways).toBeVisible();
    return ways.getByRole("listitem");
  };
  let rows = await openInfo();
  await expect(rows.first()).toContainText("mGBA");
  await expect(rows.first()).toContainText("Plays with this");
  const ares = rows.filter({ hasText: "ares" });
  await ares.getByRole("button", { name: "Favourite" }).click();
  await expect(ares.getByRole("button", { name: "Favourite" })).toHaveAttribute("aria-pressed", "true");
  await ares.getByRole("button", { name: "Plays well" }).click();
  await expect(page.getByText("Saved on this device. Sign in with GitHub to share your votes.")).toBeVisible();
  await page.getByRole("dialog").getByRole("button", { name: "Close" }).click();

  rows = await openInfo();
  await expect(rows.first()).toContainText("ares");
  await expect(rows.first()).toContainText("Your pick");
  await expect(rows.first().getByRole("button", { name: "Plays well" })).toHaveAttribute("aria-pressed", "true");
  // The ranking moved ares up, so Play now uses it.
  await expect(rows.first()).toContainText("Plays with this");
  await rows.filter({ hasText: "mGBA" }).getByRole("button", { name: "Use" }).click();
  await expect(rows.filter({ hasText: "mGBA" })).toContainText("Plays with this");
});
