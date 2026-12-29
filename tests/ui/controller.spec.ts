import type { Page } from "@playwright/test";
import { test, expect, openLibrary, plugInPad, pressPad, settled, tab } from "./fixtures";

// Controller-first navigation with a fake gamepad (standard mapping), plus the keyboard equivalents.

type Pad = { id: string };
const XBOX: Pad = { id: "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)" };
const SWITCH: Pad = { id: "Pro Controller (STANDARD GAMEPAD Vendor: 057e Product: 2009)" };
const B = { A: 0, B: 1, X: 2, Y: 3, LB: 4, RB: 5, START: 9, UP: 12, DOWN: 13, LEFT: 14, RIGHT: 15 } as const;

const plugIn = (page: Page, pad: Pad) => plugInPad(page, pad.id);
const press = pressPad;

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
    await expect(page.locator(".hint-bar")).toContainText("Play");
    await expect(page.locator(".hint-bar")).toContainText("Settings");
  });

  test("on a small screen the top bar has air, and leaves the buttons to the hint bar", async ({ page }) => {
    for (const [width, height] of [[960, 540], [620, 540]]) {
      await page.setViewportSize({ width, height });
      await press(page, B.DOWN);
      await expect(page.locator(".hint-bar")).toContainText("Tabs");
      await expect(page.locator(".hint-bar")).toContainText("Search");
      await expect(page.locator("header .pill")).toHaveCount(0);
      // Search is its magnifier, the open tab has its name, and nothing touches between the two groups.
      await expect(page.locator("header .search .label")).toBeHidden();
      await expect(page.locator("header .tab.on .label")).toBeVisible();
      const tabs = (await page.locator("header .tab").last().boundingBox())!;
      const search = (await page.locator("header .search").boundingBox())!;
      expect(search.x - (tabs.x + tabs.width), `${width}px`).toBeGreaterThan(40);
      const hints = await page.locator(".hint-bar").evaluate((bar) => bar.scrollWidth <= bar.clientWidth);
      expect(hints, `${width}px`).toBe(true);
    }
  });

  test("RomM is only its dot; a press spells it out, another opens its settings", async ({ page }) => {
    await page.setViewportSize({ width: 960, height: 540 });
    const romm = page.locator("header .romm-status");
    await expect(romm.locator(".label")).toHaveText("RomM"); // A mouse is in use: there is room, and no controller.
    await press(page, B.DOWN);
    await expect(romm.locator(".label")).toHaveCount(0);
    await expect(romm.locator(".dot.ok")).toBeVisible();
    await romm.dispatchEvent("click");
    await expect(romm.locator(".label")).toHaveText("RomM connected");
    await expect(romm.locator(".label")).toBeVisible();
    await romm.dispatchEvent("click");
    await expect(page.getByRole("navigation", { name: "Settings sections" })).toBeVisible();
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

  test.describe("in a webview that can't be asked to show focus", () => {
    test.beforeEach(async ({ page }) => {
      await page.addInitScript(() => {
        const focus = HTMLElement.prototype.focus;
        HTMLElement.prototype.focus = function (o?: FocusOptions) { focus.call(this, { preventScroll: o?.preventScroll }); };
      });
      await openLibrary(page);
    });
    const ringed = (page: Page) => page.evaluate(() => {
      const el = document.activeElement!;
      // A tile draws the ring around its picture.
      return [el, ...el.querySelectorAll("*")].some((x) => getComputedStyle(x).outlineStyle === "solid");
    });

    for (const name of ["Play", "Library", "Store", "Downloads"] as const)
      test(`${name}: every item the controller goes to after a click shows it`, async ({ page }) => {
        await tab(page, name).click();
        for (const way of [B.UP, B.UP, B.DOWN, B.RIGHT, B.DOWN]) {
          await press(page, way);
          await settled(page);
          expect(await ringed(page)).toBe(true);
        }
      });

    test("a game's info too, and the mouse gets no ring", async ({ page }) => {
      await tab(page, "Library").click();
      await expect.poll(() => ringed(page)).toBe(false);
      await page.locator("main [data-card]").first().click();
      await page.locator("main [data-card]").first().click({ button: "right" });
      await expect(page.locator(".info-pane")).toBeVisible();
      for (const way of [B.DOWN, B.DOWN, B.UP]) {
        await press(page, way);
        await settled(page);
        expect(await page.evaluate(() => !!document.activeElement?.closest(".info-pane"))).toBe(true);
        expect(await ringed(page)).toBe(true);
      }
    });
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
    // Android sends a d-pad press as both a gamepad button and an arrow key. All in the page, so a
    // slow machine doesn't hold the button long enough to repeat.
    await page.evaluate(async () => {
      const w = window as any;
      const reads = w.__padReads;
      w.__pad.buttons[15] = { pressed: true, touched: true, value: 1 };
      while (w.__padReads === reads) await new Promise((r) => requestAnimationFrame(r)); // Romora saw the button first
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true }));
      w.__pad.buttons[15] = { pressed: false, touched: false, value: 0 };
    });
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

test.describe("navigation everywhere", () => {
  test.beforeEach(async ({ page }) => {
    await plugIn(page, XBOX);
    await openLibrary(page);
  });

  test("an Xbox Wireless Controller shows Xbox glyphs", async ({ page }) => {
    await press(page, B.DOWN);
    await expect(page.locator(".hint-bar")).toContainText("A");
    await expect(page.locator(".hint-bar")).not.toContainText("CREATE");
  });

  test("the first press lands on the page, not the top bar; a row's end stays put", async ({ page }) => {
    await press(page, B.DOWN);
    const cards = page.locator("main [data-card]");
    await expect(cards.first()).toBeFocused();
    await press(page, B.RIGHT);
    await expect(cards.nth(1)).toBeFocused();
    // Home's last card: nothing to its right, so Right doesn't jump to the tabs or another row.
    const last = cards.last();
    await last.focus();
    await press(page, B.RIGHT);
    await expect(last).toBeFocused();
  });

  test("a Library folder opens on its first game and Back returns to it", async ({ page }) => {
    await press(page, B.RB);
    const folder = page.locator("main .folder").first();
    await expect(folder).toBeFocused();
    await press(page, B.A);
    await expect(page.locator("main [data-card]").first()).toBeFocused();
    await press(page, B.B);
    await expect(folder).toBeFocused();
  });

  test("Store banner: Down reaches the first row, Left and Right change slides", async ({ page }) => {
    await press(page, B.RB);
    await press(page, B.RB);
    const slide = page.locator(".hero .open");
    await expect(slide.first()).toBeFocused();
    await press(page, B.RIGHT);
    await expect(slide.nth(1)).toBeFocused();
    await press(page, B.LEFT);
    await expect(slide.first()).toBeFocused();
    await press(page, B.DOWN);
    const firstRow = page.locator("main .store-row").first().locator("[data-card]").first();
    await expect(firstRow).toBeFocused();
    // A tile's details take focus, and Back gives it to the same tile.
    await press(page, B.A);
    await expect(page.locator(".info-pane [data-primary]")).toBeFocused();
    await press(page, B.B);
    await expect(page.locator(".info-pane")).toHaveCount(0);
    await expect(page.locator("main .store-row").first().locator("[data-card]").first()).toBeFocused();
  });

  test("Settings: A enters a section, Back returns to the list, Back again closes", async ({ page }) => {
    await press(page, B.START);
    const list = page.getByRole("navigation", { name: "Settings sections" });
    await expect(list.getByRole("button", { name: "Appearance" })).toBeFocused();
    await press(page, B.DOWN);
    await press(page, B.DOWN);
    await expect(list.getByRole("button", { name: "RomM" })).toBeFocused();
    await press(page, B.A);
    await expect(page.locator(".settings-page :focus")).toHaveCount(1);
    await press(page, B.B);
    await expect(list.getByRole("button", { name: "RomM" })).toBeFocused();
    await press(page, B.B);
    await expect(list).toBeHidden();
  });

  test("A on a text field types with the on-screen keyboard", async ({ page }) => {
    await press(page, B.START);
    const list = page.getByRole("navigation", { name: "Settings sections" });
    await list.getByRole("button", { name: "RomM" }).focus();
    await press(page, B.A);
    const field = page.locator(".settings-page :focus");
    await expect(field).toHaveJSProperty("tagName", "INPUT");
    await expect(field).not.toHaveValue(""); // the saved address has loaded
    const before = await field.inputValue();
    await press(page, B.A);
    const keyboard = page.getByRole("group", { name: "On-screen keyboard" });
    await expect(keyboard).toBeVisible();
    await expect(keyboard.getByRole("button", { name: "1", exact: true })).toBeFocused();
    await press(page, B.A); // types "1"
    await press(page, B.B); // done: back on the field
    await expect(keyboard).toBeHidden();
    await expect(page.locator(".settings-page input").first()).toHaveValue(before + "1");
    await expect(page.locator(".settings-page input").first()).toBeFocused();
  });
});

test.describe("the download picker's status bubble", () => {
  test.use({ group: "played" });

  for (const [width, height] of [[1280, 720], [960, 540]]) {
    test(`never covers the explanation or the focused row at ${width}x${height}`, async ({ page }) => {
      await page.setViewportSize({ width, height });
      await plugIn(page, XBOX);
      await openLibrary(page);
      await press(page, B.RB);
      await page.getByTitle("Download Mario Kart 64").focus();
      await press(page, B.Y);
      await expect(page.locator(".info-pane, [role=dialog]").getByRole("button", { name: "Download", exact: true })).toBeFocused();
      await press(page, B.A);
      const picker = page.getByRole("dialog", { name: "How to play Mario Kart 64" });
      const row = picker.locator("[role=radio]:focus");
      const bubble = page.getByRole("tooltip");

      // The preselected one works fully: its tick says so, with its words for screen readers only.
      await expect(row).toHaveAttribute("aria-checked", "true");
      await expect(row.getByRole("img", { name: "Works here: installs, starts the game and syncs saves", exact: true })).toBeVisible();
      // Looked at once, not until it is gone: before, it went away by itself after a while.
      await settled(page);
      expect(await bubble.count()).toBe(0);

      // One with more to say explains itself, clear of the sentence and of its own row.
      await press(page, B.DOWN);
      await expect(row).toHaveAttribute("aria-checked", "false");
      await expect(bubble).toBeVisible();
      await settled(page);
      const tip = (await bubble.boundingBox())!;
      for (const text of [picker.locator(".lead"), row]) {
        const box = (await text.boundingBox())!;
        expect(tip.y >= box.y + box.height || tip.y + tip.height <= box.y).toBe(true);
      }
      expect(tip.y).toBeGreaterThanOrEqual(0);
      expect(tip.y + tip.height).toBeLessThanOrEqual(height);

      // The mouse still gets the tick's explanation.
      const tick = (await picker.locator('[aria-checked="true"]').getByRole("img", { name: /^Works here/ }).boundingBox())!;
      await page.mouse.move(tick.x + tick.width / 2, tick.y + tick.height / 2, { steps: 3 });
      await expect(bubble.filter({ hasText: /^Works here: installs, starts the game and syncs saves$/ })).toBeVisible();
    });
  }
});
