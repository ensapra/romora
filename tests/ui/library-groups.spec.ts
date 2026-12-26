import type { Page } from "@playwright/test";
import { test, expect, openLibrary, plugInPad, pressPad, settled, tab, choose } from "./fixtures";

// How the Library groups games: console folders by default, other groupings from Settings.

test("the Library opens on console folders with games, then ports, then emulators @phone", async ({ library: page }) => {
  await tab(page, "Library").click();
  const folders = page.locator("main .folder");
  await expect(folders.filter({ hasText: "Nintendo 64" })).toBeVisible();
  await expect(page.locator("main .card")).toHaveCount(0);

  await folders.filter({ hasText: "PlayStation" }).click();
  await expect(page.getByRole("heading", { name: "PlayStation", level: 2 })).toBeVisible();
  const titles = page.locator("main h3.section-title");
  await expect(titles.first()).toContainText("Games");
  await expect(titles.last()).toContainText("Emulators");
  await expect(page.getByRole("region", { name: "Emulators" })).toContainText("DuckStation");
  await expect(page.locator("main .card").filter({ hasText: "Crash Bandicoot" })).toBeVisible();
  await expect(page.locator("main .card").filter({ hasText: "Super Metroid" })).toHaveCount(0);

  // Back (or Esc, B on a controller) returns to the folders, on the one just left.
  await page.keyboard.press("Escape");
  await expect(folders.filter({ hasText: "PlayStation" })).toBeFocused();
  await folders.filter({ hasText: "PlayStation" }).click();
  await page.getByRole("button", { name: "Back to consoles" }).click();
  await expect(folders.first()).toBeVisible();
});

test("Settings changes the grouping to alphabetical, split by letter", async ({ library: page }) => {
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Library", exact: true }).click();
  const group = page.getByRole("combobox", { name: "Group games by" });
  await expect(group).toHaveValue("console");
  await choose(page, "Group games by", "A–Z");
  await page.getByRole("button", { name: "Done" }).click();

  await tab(page, "Library").click();
  // No jump strip: the sections just scroll.
  await expect(page.getByRole("navigation", { name: "Letters" })).toHaveCount(0);
  await expect(page.getByRole("region", { name: "B", exact: true })).toContainText("Banjo-Kazooie");
  await expect(page.locator("main .folder")).toHaveCount(0);
});

/** What an open game's page leaves of the screen, and whether its cover shows in the strip above. */
const openPage = (page: Page) =>
  page.evaluate(() => {
    const pane = document.querySelector(".info-pane")!.getBoundingClientRect();
    const cover = document.querySelector("[data-home-card].selected")!.getBoundingClientRect();
    return {
      // One row of covers above it, and the rest of the screen for the page.
      oneRow: pane.top - cover.top < cover.height * 1.5,
      mostOfScreen: (Math.min(pane.bottom, innerHeight) - pane.top) / innerHeight > 0.5,
      coverInView: cover.left >= 0 && cover.right <= innerWidth && cover.top >= 0 && cover.bottom <= pane.top,
    };
  });

for (const group of ["type", "letter"] as const) {
  test.describe(`a large Library group (${group})`, () => {
    test.use({ group });

    test("keeps to one row of covers over an open game's page @phone", async ({ page }, info) => {
      if (info.project.name !== "phone") await page.setViewportSize({ width: 560, height: 800 });
      await plugInPad(page, "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)");
      await openLibrary(page);
      await tab(page, "Library").click();
      const good = { oneRow: true, mostOfScreen: true, coverInView: true };
      const selected = page.locator("main [data-home-card].selected");

      // From far down the group, then on to the next games (by type, the last one is in Saves).
      await expect(page.locator("main .home-collection").first()).toBeVisible();
      const ids = await page.locator("main .home-collection [data-home-card]").evaluateAll((all) => all.map((c) => (c as HTMLElement).dataset.gameId!));
      const from = ids.length - 3;
      await page.locator(`main [data-home-card][data-game-id="${ids[from]}"]`).getByRole("button", { name: "Game info" }).click();
      await expect(page.locator(".info-pane")).toBeVisible();
      const LB = 4, RB = 5;
      for (const [press, at] of [[null, from], [RB, from + 1], [RB, from + 2], [LB, from + 1]] as const) {
        if (press) await pressPad(page, press);
        await expect(selected).toHaveAttribute("data-game-id", ids[at]);
        await settled(page);
        await expect.poll(() => openPage(page)).toEqual(good);
      }
    });
  });
}

test("a console's tile shows its game's wide art, drawn small, and the Store's stays plain @phone", async ({ page }) => {
  // The showcase library has a source of wide art; every picture answers with a drawn 4K one.
  await page.route(/^https:/, (route) => route.fulfill({ contentType: "image/svg+xml",
    body: `<svg xmlns="http://www.w3.org/2000/svg" width="3840" height="2160"><rect width="3840" height="2160" fill="#888"/></svg>` }));
  await page.goto("/?showcase");
  await tab(page, "Library").click();
  const art = page.locator("main .folder .ground.drawn canvas");
  await expect(art.first()).toBeVisible();
  // Never the picture itself, which can be 4K: a page of them would fill a handheld's memory.
  expect(await art.evaluateAll((all) => all.every((c) => (c as HTMLCanvasElement).width <= 480))).toBe(true);
  await expect(page.locator("main .folder .ground img")).toHaveCount(0);
  await tab(page, "Store").click();
  await expect(page.locator("main .folder .ground").first()).toBeAttached();
  await expect(page.locator("main .folder .ground canvas")).toHaveCount(0);
});
