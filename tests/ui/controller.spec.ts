import type { Page } from "@playwright/test";
import { test, expect, openLibrary, tab } from "./fixtures";

// Controller-first navigation with a fake gamepad (standard mapping), plus the keyboard equivalents.

type Pad = { id: string };
const XBOX: Pad = { id: "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)" };
const SWITCH: Pad = { id: "Pro Controller (STANDARD GAMEPAD Vendor: 057e Product: 2009)" };
const B = { A: 0, B: 1, X: 2, Y: 3, LB: 4, RB: 5, START: 9, UP: 12, DOWN: 13, LEFT: 14, RIGHT: 15 } as const;

/** Replaces navigator.getGamepads with one controller the test presses buttons on. */
async function plugIn(page: Page, pad: Pad) {
  await page.addInitScript((id) => {
    const state = {
      id,
      index: 0,
      connected: true,
      mapping: "standard",
      timestamp: 0,
      axes: [0, 0, 0, 0],
      buttons: Array.from({ length: 17 }, () => ({ pressed: false, touched: false, value: 0 })),
    };
    (window as any).__pad = state;
    Object.defineProperty(navigator, "getGamepads", { value: () => [state, null, null, null] });
  }, pad.id);
}

async function press(page: Page, button: number) {
  await page.evaluate((b) => {
    const p = (window as any).__pad;
    p.buttons[b] = { pressed: true, touched: true, value: 1 };
    p.timestamp = performance.now();
  }, button);
  await page.waitForTimeout(80); // a few animation frames, under the 380 ms repeat delay
  await page.evaluate((b) => {
    (window as any).__pad.buttons[b] = { pressed: false, touched: false, value: 0 };
  }, button);
  await page.waitForTimeout(60);
}

test.describe("Xbox controller", () => {
  test.beforeEach(async ({ page }) => {
    await plugIn(page, XBOX);
    await openLibrary(page);
  });

  test("bumpers switch tabs, B goes home, Start opens Settings @phone", async ({ page }) => {
    await press(page, B.RB);
    await expect(tab(page, "Library")).toHaveAttribute("aria-current", "page");
    await press(page, B.RB);
    await expect(tab(page, "Store")).toHaveAttribute("aria-current", "page");
    await press(page, B.LB);
    await expect(tab(page, "Library")).toHaveAttribute("aria-current", "page");
    await press(page, B.B);
    await expect(tab(page, "Play")).toHaveAttribute("aria-current", "page");
    // LB from the first tab wraps to the last.
    await press(page, B.LB);
    await expect(tab(page, "Downloads")).toHaveAttribute("aria-current", "page");

    await press(page, B.START);
    await expect(page.getByRole("navigation", { name: "Settings sections" })).toBeVisible();
    await press(page, B.B);
    await expect(page.getByRole("navigation", { name: "Settings sections" })).toBeHidden();
  });

  test("hint bar shows Xbox glyphs once the controller is used", async ({ page }) => {
    await press(page, B.DOWN);
    await expect(page.locator("body")).toHaveClass(/pad/);
    await expect(page.locator(".bar").last()).toContainText("Select");
    await expect(page.locator(".bar").last()).toContainText("Settings");
  });

  test("d-pad moves focus, A opens the game, Y opens info, B closes", async ({ page }) => {
    const cards = page.locator("main [data-card]");
    await cards.first().focus();
    await press(page, B.RIGHT);
    await expect(cards.nth(1)).toBeFocused();
    await press(page, B.LEFT);
    await expect(cards.first()).toBeFocused();

    // Focus the first game card and open its info with Y.
    await page.locator("main [data-card]").first().focus();
    await press(page, B.Y);
    const info = page.getByRole("dialog");
    await expect(info).toBeVisible();
    await press(page, B.B);
    await expect(info).toBeHidden();

    // A on a ready game launches it; Y opens its options.
    await page.locator("main [data-card]").first().focus();
    await press(page, B.A);
    await expect(page.getByRole("status")).toContainText("Playing");
  });

  test("controller focus looks like mouse hover, even right after a click", async ({ page }) => {
    const cards = page.locator("main [data-card]");
    await cards.first().focus();
    await page.mouse.click(2, 300); // a mouse click: the next focus would not count as visible
    await cards.first().focus();
    await press(page, B.RIGHT);
    await expect(cards.nth(1)).toBeFocused();
    expect(await cards.nth(1).evaluate((el) => el.matches(":focus-visible"))).toBe(true);
  });

  test("Up walks the page before it reaches the top bar", async ({ page }) => {
    const cards = page.locator("main [data-card]");
    await cards.last().focus();
    const inBar = () => page.evaluate(() => !!document.activeElement?.closest("[data-nav-bar]"));
    const top = await cards.first().evaluate((el) => el.getBoundingClientRect().top + scrollY);
    for (let i = 0; i < 40 && !(await inBar()); i++) {
      const before = await page.evaluate(() => document.activeElement!.getBoundingClientRect().top + scrollY);
      await press(page, B.UP);
      if (await inBar()) {
        // It left for the bar from the first row of the page.
        expect(Math.round(before)).toBeLessThanOrEqual(Math.round(top) + 60);
      }
    }
    expect(await inBar()).toBe(true);
  });

  test("input is ignored while another window (a running game) is in front", async ({ page }) => {
    await page.evaluate(() => (document.hasFocus = () => false));
    await press(page, B.RB);
    await press(page, B.START);
    await expect(tab(page, "Play")).toHaveAttribute("aria-current", "page");
    await expect(page.getByRole("navigation", { name: "Settings sections" })).toHaveCount(0);
  });

  test("the d-pad's Android key copies don't act twice", async ({ page }) => {
    await tab(page, "Library").click();
    await page.locator("main [data-card]").first().focus();
    // Android sends a d-pad press as both a gamepad button and an arrow key.
    await page.evaluate(() => {
      const p = (window as any).__pad;
      p.buttons[15] = { pressed: true, touched: true, value: 1 };
      p.timestamp = performance.now();
    });
    await page.waitForTimeout(40);
    await page.keyboard.press("ArrowRight");
    await page.evaluate(() => ((window as any).__pad.buttons[15] = { pressed: false, touched: false, value: 0 }));
    await page.waitForTimeout(60);
    const cards = page.locator("main [data-card]");
    // One step right: the second card, not the third.
    await expect(cards.nth(1)).toBeFocused();
  });
});

test("Switch controller: A and B swap places", async ({ page }) => {
  await plugIn(page, SWITCH);
  await openLibrary(page);
  await press(page, B.RB);
  await expect(tab(page, "Library")).toHaveAttribute("aria-current", "page");
  // On a Switch layout the right face button (index 1) is A (confirm) and the bottom one (0) is B (back).
  await press(page, B.A);
  await expect(tab(page, "Play")).toHaveAttribute("aria-current", "page");
});

test("keyboard: PageDown/PageUp switch tabs, Esc goes home, I opens info", async ({ page }) => {
  await openLibrary(page);
  await page.keyboard.press("PageDown");
  await expect(tab(page, "Library")).toHaveAttribute("aria-current", "page");
  await page.keyboard.press("PageDown");
  await expect(tab(page, "Store")).toHaveAttribute("aria-current", "page");
  await page.keyboard.press("PageUp");
  await expect(tab(page, "Library")).toHaveAttribute("aria-current", "page");
  await page.keyboard.press("Escape");
  await expect(tab(page, "Play")).toHaveAttribute("aria-current", "page");

  await page.locator("main [data-card]").first().focus();
  await page.keyboard.press("i");
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toBeHidden();
});

test("typing in search doesn't trigger shortcuts", async ({ page }) => {
  await openLibrary(page);
  await page.keyboard.press("Control+k");
  const search = page.getByRole("searchbox");
  await search.pressSequentially("pixel i");
  await expect(search).toHaveValue("pixel i");
  // "i" would open game info and PageDown-style keys would switch tabs; only the search panel is open.
  await expect(page.getByRole("dialog")).toHaveCount(1);
  await expect(tab(page, "Play")).toHaveAttribute("aria-current", "page");
});

test("controller changes narrow settings dropdowns and moves between them @phone", async ({ page }) => {
  await plugIn(page, XBOX);
  await openLibrary(page);
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Appearance", exact: true }).click();
  await page.setViewportSize({ width: 760, height: 900 });
  const theme = page.getByRole("combobox", { name: "Theme", exact: true });
  const icons = page.getByRole("combobox", { name: "Button icons", exact: true });
  await expect(theme).toBeVisible();
  await theme.focus();
  await press(page, B.RIGHT);
  await expect(theme).toHaveValue("light");
  await press(page, B.LEFT);
  await expect(theme).toHaveValue("dark");
  await press(page, B.DOWN);
  await expect(icons).toBeFocused();
  await press(page, B.A);
  await expect(icons).toHaveValue("xbox");
});
