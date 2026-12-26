import { test, expect, tab } from "./fixtures";

// Nothing spills sideways on a phone or a small window: every tab, Settings and the info panel.

const noSideScroll = async (page: import("@playwright/test").Page, where: string) => {
  const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(over, `${where} scrolls sideways by ${over}px`).toBeLessThanOrEqual(0);
};

test("every screen fits the width @phone", async ({ library: page }) => {
  for (const name of ["Play", "Library", "Store", "Downloads"] as const) {
    await tab(page, name).click();
    await page.waitForTimeout(350); // the fade between tabs
    await noSideScroll(page, name);
  }
  await tab(page, "Library").click();
  await page.locator("main .folder").first().click();
  await noSideScroll(page, "Console folder");
  // Long press on a phone, right click on a computer: both open the game's info.
  await page.locator("main [data-home-card] [data-card]").first().click({ button: "right" });
  await expect(page.getByRole("dialog")).toBeVisible();
  await noSideScroll(page, "Game info");
  await page.getByRole("dialog").getByRole("button", { name: "Back to games" }).click();

  await page.getByRole("button", { name: "Settings" }).click();
  for (const section of ["Appearance", "Library", "RomM", "Saves", "Achievements", "Store", "Downloads", "Addons", "Sync", "About"]) {
    await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: section, exact: true }).click();
    await noSideScroll(page, `Settings › ${section}`);
    // Phones show one section at a time, with a way back to the list.
    const back = page.getByRole("button", { name: "All settings" });
    if (await back.isVisible()) await back.click();
  }
});

test("welcome fits the width @phone", async ({ page }) => {
  await page.goto("/?plainart");
  await noSideScroll(page, "Welcome");
  await page.getByRole("button", { name: "Continue" }).click();
  await noSideScroll(page, "Welcome › RomM address");
});

test("the top bar stays on one row at every width", async ({ library: page }) => {
  for (const width of [1400, 1050, 960, 901, 900, 760, 601]) {
    await page.setViewportSize({ width, height: 800 });
    const rows = await page.evaluate(() => {
      const bar = document.querySelector("header:has(.tabs)")!;
      const mid = (el: Element) => { const r = el.getBoundingClientRect(); return r.top + r.height / 2; };
      return Math.abs(mid(bar.querySelector(".tabs")!) - mid(bar.querySelector(".tools")!));
    });
    expect(rows, `at ${width}px`).toBeLessThan(4);
  }
});

test("the top bar stays where it is on every tab", async ({ library: page }) => {
  const where = () => page.evaluate(() => {
    const at = (s: string) => { const r = document.querySelector(s)!.getBoundingClientRect(); return [r.left, r.right, r.top]; };
    return [...at("header .brand"), ...at("header .tools")].map(Math.round);
  });
  for (const width of [1280, 1920]) {
    // Low enough that some pages scroll and others don't.
    await page.setViewportSize({ width, height: 480 });
    await tab(page, "Play").click();
    const home = await where();
    for (const name of ["Library", "Store", "Downloads"] as const) {
      await tab(page, name).click();
      expect(await where(), `${name} at ${width}px`).toEqual(home);
    }
  }
});

test("pictures run up under the window's own strip", async ({ library: page }) => {
  await tab(page, "Play").click();
  const strip = page.locator(".titlebar");
  await expect(strip).toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
  expect((await page.locator(".home-backdrop").boundingBox())!.y).toBe(0);
  // Settings as its own full screen starts under the strip: no slice of the picture over it.
  await page.setViewportSize({ width: 880, height: 700 });
  await page.getByRole("button", { name: "Settings" }).click();
  await expect(page.locator(".settings:not(.windowed)")).toBeVisible();
  await expect(strip).not.toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
  await page.getByRole("button", { name: "Done" }).click();
  await expect(strip).toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
  await page.setViewportSize({ width: 1280, height: 720 });
  await tab(page, "Library").click();
  await expect(strip).not.toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
  await page.locator("main .folder").first().click();
  await page.locator("main [data-home-card] [data-card]").first().click({ button: "right" });
  const pane = page.getByRole("dialog");
  await expect(strip).toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
  await expect.poll(async () => (await pane.boundingBox())!.y).toBe(0);
  // Back keeps clear of the strip, where the window is dragged.
  expect((await pane.getByRole("button", { name: "Back to games" }).boundingBox())!.y).toBeGreaterThanOrEqual(32);
});

test("Downloads shows the speed only while something comes in", async ({ library: page }) => {
  await tab(page, "Downloads").click();
  await expect(page.getByRole("button", { name: "Clear" })).toBeVisible();
  await expect(page.getByRole("region", { name: "Downloading" })).toHaveCount(0);
  // What is done takes a line; only what still has to come keeps its bar.
  await expect(page.locator("main .done .row").first()).toBeVisible();
  await expect(page.locator("main .done").getByRole("progressbar")).toHaveCount(0);
});
