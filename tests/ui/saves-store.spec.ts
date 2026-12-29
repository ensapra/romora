import type { Page } from "@playwright/test";
import { test, expect, gameCard, openLibrary, tab, storeEmulator, storeTile } from "./fixtures";

// Settings › Saves and the Store tab (filters, install, remove). Saves themselves live in
// the game's info (library.spec.ts).

test("Settings › Saves: no conflict rule, Romora always asks", async ({ library: page }) => {
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Saves", exact: true }).click();
  await expect(page.getByRole("radiogroup", { name: "When a save changed in both places" })).toHaveCount(0);
  await expect(page.getByRole("spinbutton", { name: "Backups per save" })).toHaveValue("10");
  await expect(page.getByText("Check for new saves in the background")).toHaveCount(0); // Android only
});

test.describe("on Android", () => {
  test.use({ userAgent: "Mozilla/5.0 (Linux; Android 15; Pixel 7) AppleWebKit/537.36 Chrome/140 Mobile Safari/537.36" });

  test("Settings › Saves: syncing without Romora open is off until turned on", async ({ library: page }) => {
    await page.getByRole("button", { name: "Settings" }).click();
    const sections = page.getByRole("navigation", { name: "Settings sections" });
    await sections.getByRole("button", { name: "Saves", exact: true }).click();
    const check = page.getByRole("switch", { name: /Check for new saves in the background/ });
    const instant = page.getByRole("switch", { name: /Sync as soon as I close a game/ });
    await expect(check).toHaveAttribute("aria-checked", "false");
    await expect(instant).toHaveAttribute("aria-checked", "false");
    await instant.click();
    await sections.getByRole("button", { name: "Store", exact: true }).click();
    await sections.getByRole("button", { name: "Saves", exact: true }).click();
    await expect(instant).toHaveAttribute("aria-checked", "true");
    await expect(check).toHaveAttribute("aria-checked", "false");
    await check.click();
    await expect(check).toHaveAttribute("aria-checked", "true");
  });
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

test("Store: a banner picture that can't load gives way to the port's usual art @phone", async ({ page }) => {
  // Not a picture, so it fails to load without a network error in the console.
  await page.route(/dusklight-hero[^/]*\.jpg/, (route) => route.fulfill({ status: 200, contentType: "image/jpeg", body: "" }));
  await page.goto("/?showcase");
  await tab(page, "Store").click();
  const banner = page.getByRole("region", { name: "New and trending" });
  const slide = (id: string) => banner.locator(".slide").filter({ has: page.locator(`[data-item="${id}"]`) });
  await expect(slide("dusklight").locator(".store-art")).toBeVisible();
  await expect(slide("dusklight").locator(".hero-bg")).toHaveCount(0);
  // Only the slide whose picture failed changes.
  await expect(banner.locator(".hero-bg")).not.toHaveCount(0);
});

/** Opens the showcase's Store with the clock stopped, so the lookup of box art stays unanswered while
 * pictures load. `answer` lets it answer and waits until that shows (Longshot has only its game's box). */
async function storeBeforeLookup(page: Page) {
  await page.clock.install();
  await page.goto("/?showcase");
  await expect(page.locator("main [data-home-card]").first()).toBeVisible();
  await page.clock.runFor(2_000);
  await page.clock.pauseAt(Date.now() + 60_000);
  await tab(page, "Store").click();
  const picture = (id: string) => page.getByRole("region", { name: "For you" }).locator(`[data-item="${id}"] .store-art`);
  await expect(picture("dusklight")).toBeVisible();
  await expect(picture("longshot").locator(".shot")).toHaveCount(0);
  return {
    picture,
    answer: async () => {
      await page.clock.runFor(1_000);
      await expect(picture("longshot").locator(".shot")).toHaveCount(1);
    },
  };
}

test("Store: a port's own cover loaded before the box art is looked up stays", async ({ page }) => {
  const { picture, answer } = await storeBeforeLookup(page);
  const cover = picture("dusklight").locator('.shot.on[src*="dusklight-cover"]');
  await expect(cover).toHaveCount(1);
  await answer();
  await expect(cover).toHaveCount(1);
  await expect(picture("dusklight").locator(".recomp-art")).toHaveCount(0);
});

test("Store: a cover that failed is tried again once the box art is looked up", async ({ page }) => {
  let asked = 0;
  await page.route(/dusklight-cover[^/]*\.jpg/, (route) =>
    asked++ ? route.fallback() : route.fulfill({ status: 200, contentType: "image/jpeg", headers: { "cache-control": "no-store" }, body: "" }),
  );
  const { picture, answer } = await storeBeforeLookup(page);
  await expect(picture("dusklight").locator(".shot")).toHaveCount(0);
  await expect(picture("dusklight").locator(".recomp-art")).toBeVisible();
  await answer();
  await expect(picture("dusklight").locator('.shot.on[src*="dusklight-cover"]')).toHaveCount(1);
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

const LOSE = "Uninstall mGBA and lose saves?";
const stuckSaves = (page: Page) => page.evaluate(() => localStorage.setItem("romora-preview-stuck-saves", "1"));

test("saves that can't be brought back first are only uninstalled when the player says so @phone", async ({ library: page }) => {
  await stuckSaves(page);
  const mgba = await storeEmulator(page, "Game Boy Advance", "mGBA");
  const remove = async () => {
    await mgba.getByRole("button", { name: "Remove", exact: true }).click();
    await expect(mgba.getByRole("button", { name: "Keep" })).toBeVisible();
    await mgba.getByRole("button", { name: "Remove", exact: true }).click();
  };
  const ask = page.getByRole("dialog", { name: LOSE });
  await remove();
  await expect(ask).toContainText("Pokémon Emerald's last saves are still in it");
  await ask.getByRole("button", { name: "Keep it" }).click();
  await expect(ask).toBeHidden();
  await expect(mgba.getByRole("button", { name: "Remove", exact: true })).toBeEnabled();
  await expect(mgba.getByRole("button", { name: "Install mGBA" })).toHaveCount(0);

  await remove();
  await ask.getByRole("button", { name: "Uninstall anyway" }).last().click();
  await expect(ask).toBeHidden();
  await expect(mgba.getByRole("button", { name: "Install mGBA" })).toBeVisible();
});

test("a copy from elsewhere has to be uninstalled before Romora installs its own @phone", async ({ library: page }, info) => {
  test.skip(info.project.name !== "phone", "Android only");
  const mgba = await storeEmulator(page, "Game Boy Advance", "mGBA");
  const versions = mgba.getByRole("region", { name: "Versions" });
  const install = versions.getByRole("button", { name: "Install", exact: true }).first();
  await install.click();
  const ask = page.getByRole("dialog", { name: "Uninstall your copy of mGBA first?" });
  await expect(ask).toContainText("Uninstalling deletes its data");
  // Backing out leaves the copy, still in use.
  await ask.getByRole("button", { name: "Keep my copy" }).click();
  await expect(ask).toBeHidden();
  await expect(mgba).toContainText("Installed · latest");

  // Keeping it on Android's own screen changes nothing either.
  await install.click();
  page.once("dialog", (d) => d.dismiss());
  await ask.getByRole("button", { name: "Uninstall", exact: true }).click();
  await expect(ask.getByRole("alert")).toContainText("mGBA is still installed");
  await expect(versions.locator("li.current")).toContainText("latest");

  // Saves Romora can reach but not bring back: asked on top, and keeping it changes nothing.
  await stuckSaves(page);
  await ask.getByRole("button", { name: "Uninstall", exact: true }).click();
  const lose = page.getByRole("dialog", { name: LOSE });
  await expect(lose).toBeVisible();
  await lose.getByRole("button", { name: "Keep it" }).click();
  await expect(lose).toBeHidden();
  await expect(ask.getByRole("alert")).toContainText("mGBA is still installed");
  await page.evaluate(() => localStorage.removeItem("romora-preview-stuck-saves"));

  // Once it is gone, the install it asked for goes on by itself.
  page.once("dialog", (d) => d.accept());
  await ask.getByRole("button", { name: "Uninstall", exact: true }).click();
  await expect(ask).toBeHidden();
  await expect(versions.locator("li.current")).toContainText("v1.");

  // Romora's own copy updates without asking.
  await install.click();
  await expect(ask).toBeHidden();
});

for (const [kind, title, pick] of [
  ["progress", /^Which Pokémon Emerald save do you play with/, "Use my save.zip"],
  ["several", /^Which Pokémon Emerald save do you play with/, "Use old.zip"],
  ["unfit", /^Play Pokémon Emerald without this save/, "Start without it"],
] as const)
  test(`a save that isn't used yet is asked about before Play (${kind})`, async ({ page }) => {
    await page.addInitScript((k) => {
      if (!sessionStorage.getItem("asked")) localStorage.setItem("romora-preview-unused-save", k);
      sessionStorage.setItem("asked", "1");
    }, kind);
    await openLibrary(page);
    await gameCard(page, "Pokémon Emerald").getByRole("button", { name: /^Play / }).evaluate((el: HTMLElement) => el.click());
    const ask = page.getByRole("dialog", { name: title });
    await expect(ask).toBeVisible();
    if (kind === "progress") await expect(ask.getByRole("radio", { name: "Keep current progress" })).toBeChecked();
    const answer = ask.getByRole("radio", { name: pick });
    if (!(await answer.isChecked())) await answer.click();
    await ask.screenshot({ path: test.info().outputPath("question.png") });
    await ask.getByRole("button", { name: "Play", exact: true }).click();
    await expect(ask).toBeHidden();
    await expect.poll(() => page.evaluate(() => localStorage.getItem("romora-preview-unused-save"))).toBeNull();
  });
