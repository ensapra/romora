import type { Page } from "@playwright/test";
import { test, expect, choose, plugInPad, pressPad } from "./fixtures";

// Handhelds with two screens (the AYN Thor): what Romora sends to the screen with the game art.
// The screens themselves are Android's side (src-tauri/android/SecondScreen.kt).

test.use({ userAgent: "Mozilla/5.0 (Linux; Android 13; AYN Thor) AppleWebKit/537.36 Chrome/130 Mobile Safari/537.36", viewport: { width: 620, height: 540 } });

const shown = (page: Page) => page.evaluate(() => (window as any).__gameArt?.title as string | undefined);
const open = async (page: Page, query: string) => {
  await page.goto(`/?demo&plainart${query}`);
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
};
async function appearance(page: Page) {
  await page.getByRole("button", { name: "Settings" }).click();
  const section = page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Appearance", exact: true });
  await section.click();
}

test("the other screen follows the game in focus, then the one that is open", async ({ page }) => {
  await open(page, "&twoscreens");
  await expect.poll(() => shown(page)).toBe("The Legend of Zelda: The Minish Cap");
  const emerald = page.locator("main [data-home-card]").nth(1);
  await emerald.locator("[data-card]").focus();
  await expect.poll(() => shown(page)).toBe("Pokémon Emerald");
  await page.locator("main [data-home-card]").nth(0).locator("[data-card]").focus();
  await expect.poll(() => shown(page)).toBe("The Legend of Zelda: The Minish Cap");
  await emerald.getByRole("button", { name: "Game info" }).click();
  await expect(page.getByRole("dialog", { name: "Pokémon Emerald" })).toBeVisible();
  await expect.poll(() => shown(page)).toBe("Pokémon Emerald");
});

test("the player picks the screen for the art, or uses one screen", async ({ page }) => {
  await open(page, "&twoscreens");
  await expect.poll(() => shown(page)).toBe("The Legend of Zelda: The Minish Cap");
  await appearance(page);
  await choose(page, "Game art and games on", "Off");
  await page.evaluate(() => delete (window as any).__gameArt);
  await page.getByRole("button", { name: "Done" }).click();
  await page.locator("main [data-home-card]").nth(1).locator("[data-card]").focus();
  await page.waitForTimeout(800);
  expect(await shown(page)).toBeUndefined();
});

test("nothing changes on a device with one screen", async ({ page }) => {
  await open(page, "");
  await appearance(page);
  await expect(page.getByRole("combobox", { name: "Theme", exact: true })).toBeVisible();
  await expect(page.getByText("Two screens")).toHaveCount(0);
  expect(await shown(page)).toBeUndefined();
});

type Sent = { title: string; wallpaper: string | null; cover: string | null };
const sends = (page: Page) => page.evaluate(() => (window as any).__sent as Sent[]);
/** Opens Romora on Home with a controller, keeping everything sent to the other screen. */
async function openRecorded(page: Page, query: string) {
  await page.addInitScript(() => {
    const w = window as any;
    w.__sent = [];
    Object.defineProperty(w, "__gameArt", { configurable: true, get: () => w.__sent.at(-1), set: (art) => w.__sent.push(art) });
  });
  await plugInPad(page, "Xbox Wireless Controller");
  await page.goto(`/?${query}&plainart&twoscreens`);
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
  await page.locator("main [data-home-card]").first().locator("[data-card]").focus();
  await expect.poll(() => shown(page)).toBeTruthy();
}
const drawn = { contentType: "image/svg+xml", body: '<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080"/>' };

test("a game seen for the first time changes title and art together, once", async ({ page }) => {
  await page.route(/^https:/, (route) => route.fulfill(drawn));
  await openRecorded(page, "showcase");
  const first = await shown(page);
  await pressPad(page, 15);
  await expect.poll(() => shown(page)).not.toBe(first);
  await page.waitForTimeout(1_800); // Nothing more comes, also not when the longest wait is over.
  const all = await sends(page);
  expect(all).toHaveLength(2);
  for (const art of all) expect(art.wallpaper).toBeTruthy();
});

test("a game whose wallpaper is slow to load gets its title, then the wallpaper", async ({ page }) => {
  let hold = false;
  let release = () => {};
  const held = new Promise<void>((done) => (release = done));
  await page.route(/^https:/, async (route) => {
    if (hold) await held;
    await route.fulfill(drawn);
  });
  await openRecorded(page, "showcase");
  const first = await shown(page);
  hold = true;
  await pressPad(page, 15);
  await expect.poll(() => shown(page)).not.toBe(first);
  expect((await sends(page)).at(-1)!.wallpaper).toBeNull();
  release();
  await expect.poll(async () => (await sends(page)).at(-1)!.wallpaper).toBeTruthy();
  expect(await sends(page)).toHaveLength(3);
});

test("a game without a wallpaper or screenshot still shows, once", async ({ page }) => {
  await openRecorded(page, "demo");
  const first = await shown(page);
  await pressPad(page, 15);
  await expect.poll(() => shown(page)).not.toBe(first);
  await page.waitForTimeout(1_800);
  const all = await sends(page);
  expect(all).toHaveLength(2);
  expect(all[1].wallpaper).toBeNull();
});
