import { test, expect, tab } from "./fixtures";

// Nothing spills sideways on a phone or a small window: every tab, Settings and the info panel.

const noSideScroll = async (page: import("@playwright/test").Page, where: string) => {
  const over = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
  expect(over, `${where} scrolls sideways by ${over}px`).toBeLessThanOrEqual(0);
};

test("every screen fits the width @phone", async ({ library: page }) => {
  for (const name of ["Play", "Library", "Store", "Downloads"] as const) {
    await tab(page, name).click();
    await page.waitForTimeout(350); // tab slide animation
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
