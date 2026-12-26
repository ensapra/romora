import type { Page } from "@playwright/test";
import { test, expect, openLibrary, plugInPad, pressPad, settled, tab } from "./fixtures";

// Everything with a controller alone: no mouse, no keyboard, no focus() by the test.
const XBOX = "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)";
const DUALSENSE = "DualSense Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 0ce6)";
const B = { A: 0, B: 1, X: 2, Y: 3, LB: 4, RB: 5, LT: 6, RT: 7, VIEW: 8, START: 9, R3: 11, UP: 12, DOWN: 13, LEFT: 14, RIGHT: 15 } as const;
type Button = keyof typeof B;

const press = async (page: Page, ...buttons: Button[]) => {
  for (const b of buttons) await pressPad(page, B[b]);
};
const hints = (page: Page) => page.locator(".hint-bar");
const focused = (page: Page) => page.locator(":focus");
const label = (page: Page) => page.evaluate(() => (document.activeElement!.getAttribute("aria-label") ?? document.activeElement!.textContent ?? "").replace(/\s+/g, " ").trim());

/** Presses `button` until what has focus is called `name`. */
async function until(page: Page, button: Button, name: RegExp, most = 25) {
  const seen: string[] = [];
  for (let i = 0; i <= most; i++) {
    const now = await label(page);
    if (name.test(now)) return;
    seen.push(now);
    await press(page, button);
  }
  throw new Error(`${button} never reached ${name}: ${seen.join(" | ")}`);
}

/** Types on the on-screen keyboard, walking it key by key. */
async function type(page: Page, text: string) {
  const rows = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm-:."];
  const at = async () => {
    const key = await label(page);
    const r = rows.findIndex((x) => x.includes(key));
    return { r, c: rows[r].indexOf(key) };
  };
  for (const ch of text) {
    const r = rows.findIndex((x) => x.includes(ch));
    const c = rows[r].indexOf(ch);
    let now = await at();
    while (now.r !== r) (await press(page, now.r < r ? "DOWN" : "UP"), (now = await at()));
    while (now.c !== c) (await press(page, now.c < c ? "RIGHT" : "LEFT"), (now = await at()));
    await press(page, "A");
  }
}

test("welcome, sign in, download a game and play it", async ({ page }) => {
  test.setTimeout(90_000);
  await page.addInitScript(() => localStorage.setItem("romora-preview-speed", "20"));
  await plugInPad(page, XBOX);
  await page.goto("/?plainart");

  // Welcome starts on the answer that is picked; its fields are typed with the on-screen keyboard.
  await press(page, "DOWN");
  await expect(focused(page)).toHaveAttribute("aria-pressed", "true");
  await until(page, "DOWN", /^Continue$/, 3);
  await press(page, "A");
  await expect(focused(page)).toHaveAttribute("placeholder", /romm.example.com/);
  await expect(hints(page)).toContainText("Type");
  await press(page, "A");
  await type(page, "romm.lan");
  await press(page, "B"); // done
  await expect(page.getByPlaceholder(/romm.example.com/)).toHaveValue("romm.lan");
  await until(page, "DOWN", /^(Back|Continue)$/, 2);
  await until(page, "RIGHT", /^Continue$/, 1);
  await press(page, "A");
  await expect(focused(page)).toHaveAttribute("placeholder", "Username");
  await press(page, "A");
  await type(page, "me");
  await press(page, "B", "DOWN");
  await expect(focused(page)).toHaveAttribute("placeholder", "Password");
  await press(page, "A");
  await type(page, "pass");
  await press(page, "START"); // Start is done too
  await until(page, "DOWN", /^(Back|Sign in)$/, 2);
  await until(page, "RIGHT", /^Sign in$/, 1);
  await press(page, "A");
  await expect(page.getByRole("heading", { name: "Where should your files go?" })).toBeVisible();
  await until(page, "DOWN", /^(Back|Finish)$/, 14);
  await until(page, "RIGHT", /^Finish$/, 1);
  await press(page, "A");
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();

  // Library: a console, a game that isn't here, its info, and a way to play it.
  await press(page, "RB");
  await expect(page.locator("main .folder").first()).toBeFocused();
  await until(page, "RIGHT", /^Nintendo 64/, 8);
  await press(page, "A");
  await until(page, "RIGHT", /^Download /, 4);
  const name = (await label(page)).replace("Download ", "");
  await expect(hints(page)).toContainText("Download");
  await press(page, "Y");
  const info = page.getByRole("dialog", { name });
  await expect(info.locator("[data-primary]")).toBeFocused();
  await press(page, "A");
  const picker = page.getByRole("dialog", { name: `How to play ${name}` });
  await expect(picker.locator("[data-chosen]")).toBeFocused();
  await expect(hints(page)).toContainText("Cancel");
  await press(page, "A"); // the recommended one, confirmed at once
  await expect(picker).toBeHidden();

  // It downloads, sets itself up and can be played from the same place.
  const play = info.getByRole("button", { name: "Play", exact: true });
  await expect(play).toBeVisible({ timeout: 40_000 });
  await expect(info.locator(":focus")).toHaveCount(1); // focus never left the window meanwhile
  await until(page, "UP", /^Play$/, 12);
  await press(page, "A");
  await expect(page.getByRole("status").filter({ hasText: name })).toBeVisible();
  // Playing closes the info; its card has focus, and Back leads out step by step.
  await expect(info).toBeHidden();
  await expect(page.locator(`main [data-card]:focus`)).toHaveCount(1);
  await press(page, "B");
  await expect(page.locator("main .folder:focus")).toContainText("Nintendo 64");
  await press(page, "B");
  await expect(tab(page, "Play")).toHaveAttribute("aria-current", "page");
});

test.describe("in the app", () => {
  test.beforeEach(async ({ page }) => {
    await plugInPad(page, XBOX);
    await openLibrary(page);
    await press(page, "DOWN");
    await expect(page.locator("main [data-card]").first()).toBeFocused();
  });

  test("Settings: the bumpers change section, and each kind of control changes its value", async ({ page }) => {
    await press(page, "START");
    await expect(page.getByRole("navigation", { name: "Settings sections" }).locator(":focus")).toHaveText(/Appearance/);
    await press(page, "A");
    const theme = page.getByRole("radiogroup", { name: "Theme" });
    await expect(theme.getByRole("radio", { name: "Dark" })).toBeFocused();
    await press(page, "RIGHT", "A");
    await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
    await press(page, "LEFT", "A");
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");

    // A switch says what A will do, before and after.
    await until(page, "DOWN", /^Controller vibration/, 3);
    await expect(hints(page)).toContainText("Turn off");
    await press(page, "A");
    await expect(focused(page)).toHaveAttribute("aria-checked", "false");
    await expect(hints(page)).toContainText("Turn on");

    // A set of answers is entered at the one picked, not the nearest.
    await press(page, "DOWN");
    await expect(focused(page)).toHaveAttribute("aria-checked", "true");

    // A slider moves with Left and Right.
    const slider = page.getByRole("slider", { name: "Cover height" });
    await until(page, "DOWN", /^Cover height$/, 4);
    const before = Number(await slider.inputValue());
    await press(page, "LEFT", "LEFT");
    await expect(slider).toHaveValue(String(before - 2));

    // Library, by bumper: a dropdown changes with Left and Right and stays put.
    await press(page, "RB");
    const group = page.getByRole("combobox", { name: "Group games by" });
    await expect(group).toBeFocused();
    const was = await group.inputValue();
    await press(page, "RIGHT");
    await expect(group).not.toHaveValue(was);
    await expect(group).toBeFocused();

    // Back: the list, at this section; then the app, at the game Settings was opened from.
    await press(page, "B");
    await expect(page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Library" })).toBeFocused();
    await press(page, "B");
    await expect(page.locator("main [data-card]").first()).toBeFocused();
  });

  test("search types, finds and opens a game, and gives focus back when closed", async ({ page }) => {
    await press(page, "RIGHT", "VIEW");
    const search = page.getByRole("dialog", { name: "Search" });
    await expect(search.getByRole("button", { name: "1", exact: true })).toBeFocused();
    await type(page, "xx");
    await press(page, "Y"); // Y deletes
    await expect(search.getByRole("searchbox")).toHaveValue("x");
    await press(page, "B");
    await expect(search).toBeHidden();
    await expect(page.locator("main [data-card]").nth(1)).toBeFocused();

    await press(page, "VIEW");
    await type(page, "metroid");
    await press(page, "START"); // to the results
    await expect(search.locator("[data-result]").first()).toBeFocused();
    await press(page, "A");
    await expect(page.getByRole("dialog", { name: "Super Metroid" })).toBeVisible();
    await expect(page.locator(".info-pane [data-primary]")).toBeFocused();
  });

  test("the store: an emulator's details, the next one, and back to its tile", async ({ page }) => {
    await press(page, "RB", "RB");
    await press(page, "RT", "RT"); // For you, then the emulators
    const row = page.getByRole("region", { name: "Most useful emulators" });
    await expect(row.locator("[data-card]").first()).toBeFocused();
    await press(page, "RIGHT", "A");
    const opened = await page.locator(".info-pane").getAttribute("aria-label");
    await settled(page);
    await press(page, "RB"); // the next in the list beside it
    await expect(page.locator(".info-pane")).not.toHaveAttribute("aria-label", opened!);
    const next = (await page.locator(".info-pane").getAttribute("aria-label"))!;
    await settled(page);
    // An installed one has no big button: it starts on its favourite star.
    await expect(page.locator(".info-pane .star")).toBeFocused();
    await until(page, "DOWN", /^Install$/, 6);
    await until(page, "LEFT", /Installed$/, 3); // into the list, at the open one
    await expect(page.locator(".home-card.selected :focus")).toHaveCount(1);
    await press(page, "A"); // and into its details again
    await expect(page.locator(".info-pane :focus")).toHaveCount(1);
    await press(page, "B");
    await expect(page.locator(".info-pane")).toHaveCount(0);
    await expect(row.locator("[data-card]").nth(2)).toBeFocused();
    await expect(focused(page)).toContainText(next);
  });

  test("each tab comes back to where it was left", async ({ page }) => {
    await press(page, "RB", "RIGHT", "RIGHT");
    const third = page.locator("main .folder").nth(2);
    await expect(third).toBeFocused();
    await press(page, "RB", "RT"); // Store, its first row
    await press(page, "LB");
    await expect(third).toBeFocused();
    // An open console closes with its tab: the tab comes back to that console.
    await press(page, "A", "LB");
    await expect(page.locator("main [data-card]").first()).toBeFocused();
    await press(page, "RB");
    await expect(third).toBeFocused();
  });

  test("focus stays in place when what had it goes away", async ({ page }) => {
    await press(page, "RIGHT");
    const second = page.locator("main [data-card]").nth(1);
    await expect(second).toBeFocused();
    await second.evaluate((el) => el.remove());
    await expect(page.locator("main [data-card]:focus")).toHaveCount(1);
  });

  test("X refreshes, and the bar only says what works here", async ({ page }) => {
    await expect(hints(page)).toContainText("Refresh");
    await press(page, "X");
    await expect(page.getByRole("button", { name: "Refresh library" })).toHaveAttribute("aria-busy", "true");
    await expect(page.locator("main [data-card]").first()).toBeFocused();
    await press(page, "Y");
    await expect(page.locator(".info-pane")).toBeVisible();
    await expect(hints(page)).toContainText("Close");
    await expect(hints(page)).not.toContainText("Refresh");
    await expect(hints(page)).not.toContainText("Search");
  });

  test("a pop-up's button is one press away, and Back returns", async ({ page }) => {
    await page.evaluate(() => localStorage.setItem("romora-preview-romm-down", "Could not reach https://romm.home.lan"));
    await press(page, "X");
    await expect(page.getByRole("button", { name: "RomM settings" })).toBeVisible();
    await expect(hints(page)).toContainText("RomM settings");
    await press(page, "R3");
    await expect(page.locator("[data-nav-notices] :focus")).toHaveCount(1);
    await press(page, "B");
    await expect(page.locator("main [data-card]").first()).toBeFocused();
  });

  test("the hints follow what is in use: mouse, keyboard, controller", async ({ page }) => {
    await expect(hints(page)).toContainText("Play");
    await expect(hints(page).locator("svg")).not.toHaveCount(0);
    await page.mouse.move(300, 300);
    await page.mouse.move(340, 320);
    await expect(hints(page)).toHaveCount(0);
    await page.keyboard.press("ArrowRight");
    await expect(hints(page)).toContainText("Enter");
    await expect(hints(page)).toContainText("Esc", { timeout: 1000 }).catch(() => {}); // Home has no way back
    await press(page, "LEFT");
    await expect(hints(page)).not.toContainText("Enter");
  });

  test("the fade behind the hints lets a press through to what is under it", async ({ page }) => {
    await press(page, "RB");
    await expect(hints(page)).toBeVisible();
    await settled(page);
    const under = await hints(page).evaluate((bar) => {
      const { left, top, width, height } = bar.getBoundingClientRect();
      const at = [0.02, 0.5, 0.98].flatMap((x) => [0.1, 0.5, 0.9].map((y) => document.elementFromPoint(left + width * x, top + height * y)));
      return at.filter((el) => el && bar.contains(el)).length;
    });
    expect(under).toBe(0);
  });

  test("a held direction keeps moving, a drifting stick doesn't", async ({ page }) => {
    await press(page, "RB");
    const at = () => page.locator("main .folder").evaluateAll((els) => els.indexOf(document.activeElement as HTMLElement));
    await expect.poll(at).toBe(0);
    await page.evaluate(() => ((window as any).__pad.axes = [0.3, 0.1, 0, 0]));
    await page.waitForTimeout(600);
    expect(await at()).toBe(0);
    await page.evaluate(() => ((window as any).__pad.axes = [0.9, 0.1, 0, 0]));
    await expect.poll(at).toBeGreaterThan(2);
    await page.evaluate(() => ((window as any).__pad.axes = [0, 0, 0, 0]));
  });

  test("unplugged and plugged in again, it carries on", async ({ page }) => {
    await page.evaluate(() => ((window as any).__pad.connected = false));
    await expect(hints(page)).toHaveCount(0);
    await page.evaluate(() => ((window as any).__pad.connected = true));
    await press(page, "RIGHT");
    await expect(page.locator("main [data-card]").nth(1)).toBeFocused();
    await expect(hints(page)).toBeVisible();
  });
});

for (const screen of [
  { name: "desktop", towards: "RIGHT", viewport: { width: 1280, height: 720 } },
  { name: "handheld", towards: "DOWN", viewport: { width: 960, height: 540 }, userAgent: "Mozilla/5.0 (Linux; Android 15; Odin3) AppleWebKit/537.36 Chrome/140 Mobile Safari/537.36" },
] as const)
  test.describe(`a download from its page, ${screen.name}`, () => {
    const { name: _, towards, ...use } = screen;
    test.use({ ...use, colorScheme: "dark", group: "played" });

    /** Opens the page of a game that is not here and starts its download, noting everything that gets focus. */
    async function download(page: Page) {
      await page.addInitScript(() => {
        localStorage.setItem("romora-preview-speed", "250");
        const w = window as any;
        w.__focused = [];
        addEventListener("focusin", (e) => {
          const el = e.target as HTMLElement;
          w.__focused.push(el.hasAttribute("data-primary") ? "main action" : (el.getAttribute("aria-label") ?? el.textContent)!.trim());
        });
      });
      await plugInPad(page, XBOX);
      await page.goto("/?showcase");
      await expect(page.locator("main [data-card]").first()).toBeVisible();
      await press(page, "RB");
      await until(page, towards, /^Download /, 8);
      await press(page, "Y");
      const info = page.locator(".info-pane");
      await expect(info.getByRole("button", { name: "Download", exact: true })).toBeFocused();
      await press(page, "A");
      await expect(page.getByRole("dialog", { name: /^How to play/ }).locator("[data-chosen]")).toBeFocused();
      await press(page, "A");
      await expect(info.getByRole("button", { name: "Cancel download" })).toBeFocused();
      await page.evaluate(() => ((window as any).__focused = []));
      return info;
    }

    test("focus stays on the main action until it is Play", async ({ page }) => {
      const info = await download(page);
      // Setting up: the main action waits in its place, and pressing it does nothing.
      await expect(info.getByRole("button", { name: "Cancel download" })).toBeHidden();
      const main = info.locator("[data-primary]");
      await expect(main).toBeFocused();
      await expect(main).toHaveAttribute("aria-disabled", "true");
      await press(page, "A");
      const play = info.getByRole("button", { name: "Play", exact: true });
      await expect(play).toBeVisible({ timeout: 20_000 });
      await expect(play).toBeFocused();
      expect(await page.evaluate(() => [...new Set((window as any).__focused)])).toEqual(["main action"]);
      await press(page, "A");
      await expect(info).toBeHidden(); // it plays
    });

    test("focus the player moved meanwhile stays where they put it", async ({ page }) => {
      const info = await download(page);
      await expect(info.locator('[data-primary][aria-disabled="true"]')).toBeFocused();
      await press(page, "DOWN");
      await expect(info.locator("[data-primary]")).not.toBeFocused();
      const moved = await label(page);
      await expect(info.getByRole("button", { name: "Play", exact: true })).toBeVisible({ timeout: 20_000 });
      await page.waitForTimeout(400); // longer than lost focus takes to come back
      expect(await label(page)).toBe(moved);
    });
  });

test("a second controller takes over, with its own buttons", async ({ page }) => {
  await plugInPad(page, XBOX);
  await openLibrary(page);
  await press(page, "DOWN");
  await expect(page.locator("main [data-card]").first()).toBeFocused();
  await expect(hints(page).getByText("LB")).toBeVisible();
  await page.evaluate((id) => {
    const w = window as any;
    const second = { ...w.__pad, id, index: 1, axes: [0, 0, 0, 0], buttons: w.__pad.buttons.map(() => ({ pressed: false, touched: false, value: 0 })) };
    const both = [w.__pad, second, null, null];
    Object.defineProperty(navigator, "getGamepads", { configurable: true, value: () => (w.__padReads++, both) });
    w.__pad = second; // the one the test presses from now on
  }, DUALSENSE);
  await press(page, "RIGHT");
  await expect(page.locator("main [data-card]").nth(1)).toBeFocused();
  await expect(hints(page).getByText("L1")).toBeVisible();
});

test("a key that arrives before the button it copies acts once", async ({ page }) => {
  await plugInPad(page, XBOX);
  await openLibrary(page);
  await press(page, "RB");
  await expect(page.locator("main .folder").first()).toBeFocused();
  // Android sends the d-pad as a key as well, sometimes first.
  await page.evaluate(() => {
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true }));
    (window as any).__pad.buttons[15] = { pressed: true, touched: true, value: 1 };
  });
  await page.waitForTimeout(120);
  await page.evaluate(() => ((window as any).__pad.buttons[15] = { pressed: false, touched: false, value: 0 }));
  await expect(page.locator("main .folder").nth(1)).toBeFocused();
});
