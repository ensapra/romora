import type { Page } from "@playwright/test";
import { test, expect, gameCard, openLibrary, plugInPad, pressPad, tab } from "./fixtures";

// What lies over what, and what Back and typing do in it (src/lib/input/layers.ts).

const XBOX = "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)";
const SWITCH = "Pro Controller (STANDARD GAMEPAD Vendor: 057e Product: 2009)";
const B = { B: 1, START: 9, DOWN: 13, RIGHT: 15 } as const;
const onPhone = (page: Page) => page.viewportSize()!.width <= 600;
const openInfo = async (page: Page, name: string) => {
  await gameCard(page, name).getByRole("button", { name: "Game info" }).click();
  return page.getByRole("dialog", { name });
};
const focusSecond = async (page: Page) => {
  const cards = page.locator("main [data-card]");
  await pressPad(page, B.DOWN);
  await expect(cards.first()).toBeFocused();
  await pressPad(page, B.RIGHT);
  await expect(cards.nth(1)).toBeFocused();
  return cards.nth(1);
};
const reload = async (page: Page) => {
  await page.keyboard.press("F5");
  const button = page.getByRole("button", { name: "Refresh library", includeHidden: true });
  await expect(button).toHaveAttribute("aria-busy", "true");
  await expect(button).toHaveAttribute("aria-busy", "false", { timeout: 10_000 });
};

test("a question opened from a port's details over a game's info is in front of both @phone", async ({ library: page }, info) => {
  test.skip(info.project.name !== "phone", "Android only");
  const game = await openInfo(page, "Pokémon Emerald");
  await game.getByRole("button", { name: "About mGBA" }).click();
  const app = page.getByRole("dialog", { name: "mGBA", exact: true });
  await app.getByRole("region", { name: "Versions" }).getByRole("button", { name: "Install", exact: true }).first().click();
  const ask = page.getByRole("dialog", { name: "Uninstall your copy of mGBA first?" });
  await ask.getByRole("button", { name: "Keep my copy" }).click(); // fails when something covers it
  await expect(ask).toBeHidden();
  await expect(app).toBeVisible();
});

test("a question that comes up over Settings has the controller, and Back leaves Settings open", async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem("romora-preview-conflict", "1"));
  await plugInPad(page, XBOX);
  await openLibrary(page);
  await pressPad(page, B.START);
  const settings = page.getByRole("dialog", { name: "Settings" });
  await expect(settings).toBeVisible();
  // A game starts from outside Romora meanwhile.
  await gameCard(page, "Pokémon Emerald").getByRole("button", { name: /^Play / }).evaluate((el: HTMLElement) => el.click());
  const ask = page.getByRole("dialog", { name: /^Which Pokémon Emerald save/ });
  await expect(ask).toBeVisible();
  await expect(ask.locator(":focus")).toHaveCount(1);
  await pressPad(page, B.DOWN);
  await expect(ask.locator(":focus")).toHaveCount(1);
  await pressPad(page, B.B);
  await expect(ask).toBeHidden();
  await expect(settings).toBeVisible();
  await expect(settings.locator(":focus")).toHaveCount(1);
});

test("Settings covers a game's info and the games beside it", async ({ page }) => {
  await plugInPad(page, XBOX);
  await openLibrary(page);
  await openInfo(page, "Pokémon Emerald");
  await pressPad(page, B.START);
  await expect(page.getByRole("dialog", { name: "Settings" })).toBeVisible();
  const covered = await page.locator(".home-focused main [data-card]").first().evaluate((el) => {
    const r = el.getBoundingClientRect();
    return !el.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2));
  });
  expect(covered).toBe(true);
});

test("on a phone, Back in a section goes to the list of sections, then closes Settings @phone", async ({ library: page }) => {
  test.skip(!onPhone(page), "phone layout only");
  await page.getByRole("button", { name: "Settings" }).click();
  const sections = page.getByRole("navigation", { name: "Settings sections" });
  await sections.getByRole("button", { name: "Library", exact: true }).click();
  await expect(sections).toBeHidden();
  await page.keyboard.press("Escape"); // Android's Back does the same
  await expect(sections).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator(".settings")).toHaveCount(0);
});

test("a half-typed playthrough name and an open list survive a reload of the library @phone", async ({ library: page }) => {
  const saves = (await openInfo(page, "Pokémon Emerald")).getByRole("region", { name: "Saves" });
  await saves.getByRole("button", { name: "Show saves of default" }).click();
  await saves.getByRole("button", { name: "+ New playthrough" }).click();
  const name = saves.getByRole("textbox", { name: "New playthrough name" });
  await name.fill("Nuzl");
  await reload(page);
  await page.waitForTimeout(600); // the saves would have loaded again
  await expect(name).toHaveValue("Nuzl");
  await expect(saves.getByRole("list", { name: "Saves of default" })).toBeVisible();
});

test("Esc and B in a new playthrough's name only close the form", async ({ page }) => {
  await plugInPad(page, XBOX);
  await openLibrary(page);
  const info = await openInfo(page, "Pokémon Emerald");
  const name = info.getByRole("textbox", { name: "New playthrough name" });
  const add = info.getByRole("button", { name: "+ New playthrough" });
  for (const back of [() => page.keyboard.press("Escape"), () => pressPad(page, B.B)]) {
    await add.click();
    await expect(name).toBeFocused();
    await back();
    await expect(name).toHaveCount(0);
    await page.waitForTimeout(400); // the info would be fading out
    await expect(add).toBeVisible();
  }
});

test("Refresh keeps the game picked on Home", async ({ page }) => {
  await plugInPad(page, XBOX);
  await openLibrary(page);
  const second = await focusSecond(page);
  const title = await page.locator(".console-home h1").innerText();
  await page.evaluate(() => {
    const w = window as any;
    new MutationObserver(() => (w.__gone ||= !document.querySelector(".console-home"))).observe(document.body, { childList: true, subtree: true });
  });
  await reload(page);
  expect(await page.evaluate(() => (window as any).__gone)).toBeFalsy();
  await expect(second).toBeFocused();
  await expect(page.locator(".console-home h1")).toHaveText(title);
});

test("a list that is drawn again gives focus back to the same item, not the first", async ({ page }) => {
  await plugInPad(page, XBOX);
  await openLibrary(page);
  const second = await focusSecond(page);
  // Gone until focus has been missed, back with the first item a moment before the second.
  await page.evaluate(async () => {
    const list = document.querySelector(".home-collection")!;
    const cards = [...list.children];
    const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
    for (const c of cards) c.remove();
    await wait(250);
    list.append(cards[0]);
    await wait(60);
    list.append(...cards.slice(1));
  });
  await expect(second).toBeFocused();
});

test("with a result in focus, every letter goes into Search", async ({ library: page }) => {
  await page.keyboard.press("Control+k");
  const search = page.getByRole("searchbox");
  await search.fill("me");
  for (const letter of ["x", "i", "/"]) {
    const before = await search.inputValue();
    await page.locator("[data-result], .clear-field").first().focus();
    await page.keyboard.press(letter);
    await expect(search).toHaveValue(before + letter);
    await expect(search).toBeFocused();
  }
  await page.keyboard.press("Escape");
  await expect(search).toHaveCount(0);
});

test("Nintendo's B, which Android also sends as Enter, only goes back", async ({ page }) => {
  await plugInPad(page, SWITCH);
  await openLibrary(page);
  await tab(page, "Library").click();
  const enter = await page.evaluate(async () => {
    const w = window as any;
    const reads = w.__padReads;
    w.__pad.buttons[0] = { pressed: true, touched: true, value: 1 };
    while (w.__padReads < reads + 2) await new Promise((r) => requestAnimationFrame(r));
    const key = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
    window.dispatchEvent(key);
    w.__pad.buttons[0] = { pressed: false, touched: false, value: 0 };
    return { dropped: key.defaultPrevented };
  });
  expect(enter.dropped).toBe(true);
  await expect(tab(page, "Play")).toHaveAttribute("aria-current", "page");
});
