import type { Page } from "@playwright/test";
import { test, expect, openLibrary, plugInPad, pressPad, settled, tab } from "./fixtures";

const homeCards = (page: Page) => page.locator("main [data-home-card]");
// By the artwork button's label: with options open the cover shows no text.
const cardButton = (page: Page, name: string) =>
  page.locator("main [data-home-card]").filter({ has: page.locator(`[data-card][aria-label*="${name}"]`) });

test("Home contains only installed games in latest-play order without a second library heading @phone", async ({ library: page }) => {
  await expect(tab(page, "Play")).toHaveAttribute("aria-current", "page");
  await expect(homeCards(page)).toHaveCount(2);
  await expect(homeCards(page).nth(0).locator("[data-card]")).toHaveAttribute("aria-label", /The Legend of Zelda: The Minish Cap/);
  await expect(homeCards(page).nth(1).locator("[data-card]")).toHaveAttribute("aria-label", /Pokémon Emerald/);
  await expect(page.locator("main")).not.toContainText("Crash Bandicoot");
  await expect(page.locator("main")).not.toContainText("Storage");
  await expect(page.locator("main h2, main h3")).toHaveCount(0);

});

test("Home names the console over the title, and no genres @phone", async ({ library: page }) => {
  await expect(page.locator(".home-screen .platform")).toHaveText("Game Boy Advance");
});

test("Home selects games across one cover shelf and keeps the existing navigation @phone", async ({ library: page }) => {
  const first = homeCards(page).nth(0);
  const second = homeCards(page).nth(1);
  await first.locator("[data-card]").focus();
  await expect(page.locator("main h1")).toHaveText("The Legend of Zelda: The Minish Cap");
  await page.keyboard.press("ArrowRight");
  await expect(second.locator("[data-card]")).toBeFocused();
  await expect(second).toHaveClass(/selected/);
  await expect(page.locator("main h1")).toHaveText("Pokémon Emerald");
  const a = await first.boundingBox(), b = await second.boundingBox();
  expect(a && b && b.x > a.x).toBeTruthy();
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
  await expect(page.locator("main")).not.toContainText("Installed");
  await expect(page.locator("main .dots")).toHaveCount(0);
  await second.getByRole("button", { name: "Game info" }).click();
  await expect(page.getByRole("dialog", { name: "Pokémon Emerald" })).toBeVisible();
});

test("focused collection stays side by side on a compact desktop and wide monitor", async ({ library: page }) => {
  for (const viewport of [{ width: 900, height: 860 }, { width: 1920, height: 1080 }]) {
    await page.setViewportSize(viewport);
    const opener = cardButton(page, "Pokémon Emerald").getByRole("button", { name: "Game info" });
    await opener.click();
    const panel = page.getByRole("dialog", { name: "Pokémon Emerald" });
    await expect(panel).toBeVisible();
    await page.waitForTimeout(450);
    const panelBox = await panel.boundingBox();
    const railBox = await homeCards(page).first().boundingBox();
    expect(panelBox && railBox).toBeTruthy();
    if (panelBox && railBox) expect(panelBox.x).toBeGreaterThan(railBox.x + railBox.width);
    await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
    await panel.getByRole("button", { name: "Back to games" }).click();
    await expect(panel).toBeHidden();
  }
});

test("Home options open below the strip of games and restore its position and focus @phone", async ({ library: page }) => {
  const selected = cardButton(page, "Pokémon Emerald");
  const opener = selected.getByRole("button", { name: "Game info" });
  await opener.focus();
  // Adaptive widths settle after the artwork loads; opening options must preserve
  // that loaded layout rather than the placeholder's initial aspect ratio.
  await expect.poll(() => homeCards(page).evaluateAll((cards) => cards.every((card) => {
    const image = card.querySelector("img");
    return image?.complete && image.naturalWidth > 0;
  }))).toBe(true);
  await settled(page);
  const before = await selected.boundingBox();
  await opener.click();
  const dialog = page.getByRole("dialog", { name: "Pokémon Emerald" });
  await expect(dialog).toBeVisible();
  await expect(page.locator(".home-focused")).toBeVisible();
  await page.waitForTimeout(450); // allow the focus layout transition to settle before measuring.
  const card = await selected.boundingBox();
  const panel = await dialog.boundingBox();
  // Narrow screens: one strip of games on top, options below (bottoms line up). Wider: a column
  // beside the options, every game lined up on the edge next to the panel.
  const narrow = (page.viewportSize()?.width ?? 1280) <= 800;
  const railEdges = await homeCards(page).evaluateAll((els, n) => els.map((el) => Math.round(n ? el.getBoundingClientRect().bottom : el.getBoundingClientRect().right)), narrow);
  expect(before && card && panel).toBeTruthy();
  if (card && panel) {
    if (narrow) expect(panel.y).toBeGreaterThanOrEqual(card.y + card.height - 1);
    else expect(panel.x).toBeGreaterThan(card.x + card.width);
  }
  expect(new Set(railEdges).size).toBe(1);
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
  await dialog.getByRole("button", { name: "Back to games" }).click();
  await expect(dialog).toBeHidden();
  await expect.poll(async () => {
    const after = await selected.boundingBox();
    return before && after ? Math.abs(after.x - before.x) + Math.abs(after.y - before.y) : Infinity;
  }).toBeLessThan(2);
  await expect(selected.locator("[data-card]")).toBeFocused();
  await expect(page.locator(".home-focused")).toHaveCount(0);

  await opener.click();
  await expect(dialog).toBeVisible();
  const other = cardButton(page, "The Legend of Zelda: The Minish Cap");
  const otherOpener = other.locator("[data-card]");
  await otherOpener.click();
  const otherDialog = page.getByRole("dialog", { name: "The Legend of Zelda: The Minish Cap" });
  await expect(otherDialog).toBeVisible();
  await expect(page.getByRole("dialog", { name: "Pokémon Emerald" })).toHaveCount(0);
  await expect(otherDialog.locator("h2")).toHaveText("The Legend of Zelda: The Minish Cap");
  // The opened game is the selected card in the rail (the info window has no picture of its own).
  await expect(other).toHaveClass(/selected/);
});

test("keyboard opens Home options and Escape returns to the focused game @phone", async ({ library: page }) => {
  const selected = cardButton(page, "Pokémon Emerald");
  const opener = selected.getByRole("button", { name: "Game info" });
  await opener.focus();
  await page.keyboard.press("i");
  const dialog = page.getByRole("dialog", { name: "Pokémon Emerald" });
  await expect(dialog).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(selected.locator("[data-card]")).toBeFocused();
});

test("controller opens and closes Home options @phone", async ({ page }) => {
  await plugInPad(page, "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)");
  await openLibrary(page);
  const press = (button: number) => pressPad(page, button);
  await homeCards(page).first().locator("button").first().focus();
  await press(3); // Y opens options on Xbox.
  const dialog = page.getByRole("dialog", { name: /The Legend of Zelda: The Minish Cap/ });
  await expect(dialog).toBeVisible();
  await settled(page); // Let the collection settle into its controller rail.
  // Left exits the details panel into the game column; on a phone the games are a strip over it, so Up does.
  const narrow = (page.viewportSize()?.width ?? 1280) <= 800;
  await press(narrow ? 12 : 14);
  await expect(homeCards(page).first().locator("[data-card]")).toBeFocused();
  // Down selects the next game in the column; on a phone the games run in a strip, so Right does.
  await press(narrow ? 15 : 13);
  await expect(homeCards(page).nth(1).locator("[data-card]")).toBeFocused();
  await press(0); // A opens that game's details while the column stays visible.
  await expect(page.getByRole("dialog", { name: "Pokémon Emerald" })).toBeVisible();
  await press(1); // B closes the panel.
  await expect(page.getByRole("dialog", { name: "Pokémon Emerald" })).toBeHidden();
  await expect(homeCards(page).nth(1).locator("[data-card]")).toBeFocused();
});

test("Home fills the viewport without vertical scrolling at every window size @phone", async ({ library: page }) => {
  // Even the largest cover preference must fit short windows and phone landscape.
  await page.evaluate(() => {
    const prefs = JSON.parse(localStorage.getItem("romora-prefs") ?? "{}");
    localStorage.setItem("romora-prefs", JSON.stringify({ ...prefs, coverSize: 10 }));
  });
  await page.reload();
  for (const viewport of [
    { width: 1920, height: 1080 }, { width: 1280, height: 720 },
    { width: 900, height: 500 }, { width: 393, height: 727 }, { width: 740, height: 360 },
  ]) {
    await page.setViewportSize(viewport);
    await expect(page.getByRole("button", { name: "Play", exact: true })).toBeInViewport();
    await expect.poll(() => page.evaluate(() => ({
      x: document.documentElement.scrollWidth - document.documentElement.clientWidth,
      y: document.documentElement.scrollHeight - document.documentElement.clientHeight,
    }))).toEqual({ x: 0, y: 0 });
    const bounds = await page.locator(".home-screen").boundingBox();
    expect(bounds?.width).toBe(viewport.width);
    await page.mouse.wheel(0, 800);
    expect(await page.evaluate(() => window.scrollY)).toBe(0);
  }
  await tab(page, "Library").click();
  await expect(page.locator(".home-screen")).toHaveCount(0);
  expect(await page.locator("body").evaluate((el) => getComputedStyle(el).overflowY)).not.toBe("hidden");
});

test("Home selection respects reduced motion @phone", async ({ library: page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  for (const index of [0, 1]) {
    const card = homeCards(page).nth(index);
    await card.locator("[data-card]").focus();
    const cover = card.locator("img");
    await expect(cover).toBeVisible();
    expect(await cover.evaluate((el) => getComputedStyle(el).animationName)).toBe("none");
    await settled(page);
  }
});

for (const screen of [
  { name: "desktop", viewport: { width: 1280, height: 760 } },
  { name: "handheld", viewport: { width: 960, height: 540 }, userAgent: "Mozilla/5.0 (Linux; Android 15; Odin3) AppleWebKit/537.36 Chrome/140 Mobile Safari/537.36" },
  { name: "phone", viewport: { width: 412, height: 892 }, userAgent: "Mozilla/5.0 (Linux; Android 15; Pixel 7) AppleWebKit/537.36 Chrome/140 Mobile Safari/537.36" },
]) {
  test.describe(`the row of covers on a ${screen.name}`, () => {
    test.use({ viewport: screen.viewport, ...(screen.userAgent ? { userAgent: screen.userAgent } : {}) });

    test("starts at its start and shows each focused cover's whole ring", async ({ page }) => {
      await plugInPad(page, "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)");
      await page.goto("/?showcase");
      const cards = homeCards(page);
      await expect(cards.first()).toHaveClass(/selected/);
      const rail = page.locator(".home-collection");

      /** Waits for the row to come to rest, then measures it and the ring of the cover in front. */
      const atRest = async () => {
        await settled(page);
        return rail.evaluate(async (el) => {
          for (let last = NaN, still = 0; still < 15; last = el.scrollLeft) {
            await new Promise(requestAnimationFrame);
            still = el.scrollLeft === last ? still + 1 : 0;
          }
          const cover = el.querySelector(".selected [data-card]")!;
          const style = getComputedStyle(cover);
          const ring = parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset);
          const r = el.getBoundingClientRect(), c = cover.getBoundingClientRect();
          return { scroll: el.scrollLeft, left: c.left - ring - r.left, right: r.right - c.right - ring, x: c.left,
            title: document.querySelector("main h1")!.getBoundingClientRect().left };
        });
      };
      const expectStart = async () => {
        const at = await atRest();
        expect(at.scroll).toBe(0);
        expect(at.x).toBeCloseTo(at.title, 0);
        expect(at.left).toBeGreaterThanOrEqual(0);
      };

      await expectStart();
      const steps = 6; // Far enough to scroll the row on every screen.
      await cards.first().locator("[data-card]").focus();
      await expectStart();
      const right = Array.from({ length: steps }, (_, i) => [15, i + 1]);
      const left = Array.from({ length: steps }, (_, i) => [14, steps - 1 - i]);
      let furthest = 0;
      for (const [button, index] of [...right, ...left]) {
        await pressPad(page, button);
        await expect(cards.nth(index).locator("[data-card]")).toBeFocused();
        const at = await atRest();
        furthest = Math.max(furthest, at.scroll);
        expect(at.left, `left of the ring on cover ${index}`).toBeGreaterThanOrEqual(0);
        expect(at.right, `right of the ring on cover ${index}`).toBeGreaterThanOrEqual(0);
      }
      expect(furthest).toBeGreaterThan(0);
      await expectStart();
    });
  });
}

const android = "Mozilla/5.0 (Linux; Android 15; Odin3) AppleWebKit/537.36 Chrome/140 Mobile Safari/537.36";
for (const screen of [
  { name: "a desktop", url: "/?showcase", viewport: { width: 1280, height: 720 } },
  { name: "a handheld", url: "/?showcase", viewport: { width: 960, height: 540 }, userAgent: android, hasTouch: true },
  { name: "a handheld with two screens", url: "/?showcase&twoscreens", viewport: { width: 620, height: 540 }, userAgent: android, hasTouch: true },
  { name: "a phone", url: "/?showcase", viewport: { width: 412, height: 892 }, userAgent: android, hasTouch: true },
]) {
  test.describe(`Home's Play button on ${screen.name}`, () => {
    const { name: _, url, ...use } = screen;
    test.use(use);

    test("steps aside for a controller without moving anything", async ({ page }) => {
      await plugInPad(page, "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)");
      await page.goto(url);
      const play = page.locator(".console-home .actions button");
      const cards = homeCards(page);
      const hintBar = page.locator(".hint-bar");
      const focusedCover = (n: number) => expect(cards.nth(n).locator("[data-card]")).toBeFocused();
      const places = async () => {
        await settled(page);
        return page.evaluate(() => [".console-home h1", ".home-card.selected [data-card]", ".home-collection", ".home-backdrop"].map((s) => {
          const { x, y, width, height } = document.querySelector(s)!.getBoundingClientRect();
          return [x, y, width, height].map(Math.round);
        }));
      };
      const usePointer = async () => {
        if (screen.hasTouch) await page.touchscreen.tap(5, screen.viewport.height / 2);
        else await page.mouse.move(5, screen.viewport.height / 2);
        await expect(hintBar).toHaveCount(0);
      };

      await cards.first().locator("[data-card]").focus();
      await expect(play).toBeVisible();
      const before = await places();

      await pressPad(page, 14); // Left: already on the first cover, so only the input changes.
      await expect(hintBar).toContainText("Play");
      await expect(play).toBeHidden();
      await focusedCover(0);
      expect(await places()).toEqual(before);
      if (screen.viewport.width > 600) {
        await pressPad(page, 13); // Down: nothing there to go to.
        await focusedCover(0);
      }

      await usePointer();
      await expect(play).toBeVisible();
      expect(await places()).toEqual(before);

      // Focus left on the button goes to the game it plays, not to the cover nearest to it.
      await play.focus();
      await pressPad(page, 14);
      await expect(play).toBeHidden();
      await focusedCover(0);

      await page.keyboard.press("ArrowRight");
      await focusedCover(1);
      await expect(play).toBeVisible();
      await page.keyboard.press("ArrowRight");
      await focusedCover(2);

      // A still plays: the game moves to the front of the row. (Left, as Right this soon after its key
      // would pass for Android's copy of it: input/copies.ts.)
      await pressPad(page, 14);
      await focusedCover(1);
      await expect(play).toBeHidden();
      const id = await cards.nth(1).getAttribute("data-game-id");
      await pressPad(page, 0);
      await expect(cards.first()).toHaveAttribute("data-game-id", id!);
      await focusedCover(0);
    });
  });
}

test.describe("playing a game from the row of covers", () => {
  test.use({ viewport: { width: 960, height: 540 }, userAgent: "Mozilla/5.0 (Linux; Android 15; Odin3) AppleWebKit/537.36 Chrome/140 Mobile Safari/537.36" });

  for (const position of [2, 4, 5, 7]) {
    test(`brings game ${position} to the start of the row, in full view`, async ({ page }) => {
      // Covers of mixed shapes, as in a real library: the row lays itself out again as they load.
      await page.route(/^https?:\/\/(?!localhost[:/])/, (route) => {
        const width = [200, 215, 300, 430][route.request().url().length % 4];
        return route.fulfill({ contentType: "image/svg+xml", body:
          `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="300"><rect width="100%" height="100%" fill="teal"/></svg>` });
      });
      await plugInPad(page, "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)");
      await page.goto("/?showcase");
      const cards = homeCards(page);
      await cards.first().locator("[data-card]").focus();
      for (let i = 1; i < position; i++) {
        await pressPad(page, 15);
        await expect(cards.nth(i).locator("[data-card]")).toBeFocused();
      }
      const id = await cards.nth(position - 1).getAttribute("data-game-id");
      await page.waitForTimeout(700); // The row has come to rest on the cover, as when a player picks one.
      await pressPad(page, 0);
      await expect(cards.first()).toHaveAttribute("data-game-id", id!);
      await page.waitForTimeout(1000); // The row must stay at its start, not only pass it.
      await expect(cards.first()).toHaveClass(/selected/);
      await expect(cards.first().locator("[data-card]")).toBeFocused();
      const at = await page.locator(".home-collection").evaluate((el) => ({
        scroll: el.scrollLeft,
        inset: Math.round(el.querySelector(".selected [data-card]")!.getBoundingClientRect().left - el.getBoundingClientRect().left - parseFloat(getComputedStyle(el).paddingLeft)) + 0, // Never -0.
      }));
      expect(at).toEqual({ scroll: 0, inset: 0 });
    });
  }
});

test("the games run to both edges of the screen @phone", async ({ page }) => {
  await page.goto("/?showcase");
  const row = (await page.locator(".home-collection").boundingBox())!;
  expect(row.x).toBe(0);
  expect(row.width).toBe(page.viewportSize()!.width);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
});

test("the title sits right above the covers", async ({ page }) => {
  await page.goto("/?showcase");
  for (const viewport of [{ width: 1280, height: 720 }, { width: 960, height: 540 }, { width: 620, height: 540 }]) {
    await page.setViewportSize(viewport);
    const facts = (await page.locator(".details dl").boundingBox())!;
    const cover = (await page.locator(".home-collection [data-card]").first().boundingBox())!;
    const gap = cover.y - (facts.y + facts.height);
    expect(gap, `${viewport.width}px`).toBeGreaterThan(8);
    expect(gap, `${viewport.width}px`).toBeLessThan(48);
  }
});

// The worst case for each theme: a wallpaper as bright (or as dark) as it gets, right behind the words.
// The title and its facts have a shadow of their own besides, which is not measured here.
for (const [theme, wallpaper] of [["dark", "#fff"], ["light", "#000"]] as const) {
  test(`header labels and the title stay readable over a ${wallpaper} wallpaper in the ${theme} theme @phone`, async ({ page }) => {
    await page.route(/^https?:\/\/(?!localhost[:/])/, (route) => route.fulfill({
      status: 200, contentType: "image/svg+xml",
      body: `<svg xmlns="http://www.w3.org/2000/svg" width="1920" height="1080"><rect width="1920" height="1080" fill="${wallpaper}"/></svg>`,
    }));
    await page.addInitScript((t) => localStorage.setItem("romora-prefs", JSON.stringify({ theme: t })), theme);
    await page.goto("/?showcase");
    await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
    const own = page.viewportSize()!;
    for (const viewport of own.width > 600 ? [own, { width: 960, height: 540 }, { width: 620, height: 540 }] : [own]) {
      await page.setViewportSize(viewport);
      await expect(page.locator(".home-backdrop .wallpaper")).toBeVisible();
      await settled(page);
      // What is painted behind the labels: the same screen with only the labels and icons gone.
      const shot = await page.screenshot({ scale: "css", style: "header .label, header svg, header kbd, .words > * { opacity: 0 !important; }" });
      const contrasts = await page.evaluate(async (png) => {
        const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${png}`)).blob());
        const canvas = new OffscreenCanvas(image.width, image.height).getContext("2d")!;
        canvas.drawImage(image, 0, 0);
        const luminance = (rgb: ArrayLike<number>) => [0.2126, 0.7152, 0.0722].reduce((sum, weight, i) => {
          const c = rgb[i] / 255;
          return sum + weight * (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
        }, 0);
        return [...document.querySelectorAll("header .tab .label, header .tab svg, header .tools > .btn .label, header .tools > .btn svg, .details h1, .details .platform, .details dd, .details dt")].flatMap((el) => {
          const words = document.createRange(); // The words themselves, not the row they are in.
          words.selectNodeContents(el);
          const box = el.closest(".details") ? words.getBoundingClientRect() : el.getBoundingClientRect();
          if (!box.width) return [];
          const ink = luminance(getComputedStyle(el).color.match(/[\d.]+/g)!.map(Number));
          const { data } = canvas.getImageData(box.x, box.y, box.width, box.height);
          let worst = Infinity;
          for (let i = 0; i < data.length; i += 4) {
            const behind = luminance(data.subarray(i, i + 3));
            worst = Math.min(worst, (Math.max(ink, behind) + 0.05) / (Math.min(ink, behind) + 0.05));
          }
          return [{ label: el.closest("button")?.textContent!.trim() || el.closest("button")?.ariaLabel || el.textContent!, needs: el.closest(".details") ? 3 : 4.5, worst: Math.round(worst * 100) / 100 }];
        });
      }, shot.toString("base64"));
      expect(contrasts.length).toBeGreaterThan(4);
      expect(contrasts.filter(({ worst, needs }) => worst < needs), `contrast at ${viewport.width}x${viewport.height}`).toEqual([]);
    }
  });
}

test("the games beside an opened game are there at once, without gliding to it", async ({ page }) => {
  await plugInPad(page, "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)");
  // One long list, so the opened game is far down it.
  await page.addInitScript(() => localStorage.setItem("romora-prefs", JSON.stringify({ libraryGroup: "type" })));
  await page.goto("/?showcase");
  await tab(page, "Library").click();
  const card = homeCards(page).nth(20).locator("[data-card]");
  await card.focus();
  await settled(page);
  // Where the list is on every frame, from before it opens.
  await page.evaluate(() => {
    const seen: number[] = ((window as unknown as { seen: number[] }).seen = []);
    const look = () => { const el = document.querySelector(".home-collection:has(.selected)"); if (el) seen.push(Math.round(el.scrollTop)); requestAnimationFrame(look); };
    look();
  });
  await pressPad(page, 3);
  await expect(page.locator("main .home-card.selected")).toHaveCount(1);
  await page.waitForTimeout(900);
  const seen = await page.evaluate(() => (window as unknown as { seen: number[] }).seen);
  expect(seen.at(-1)).toBeGreaterThan(0);
  expect(Math.max(...seen) - Math.min(...seen)).toBeLessThanOrEqual(2);
});

/** Opens the info of a game on Home, its covers taking a moment to load again. */
async function openFromHome(page: Page) {
  await plugInPad(page, "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)");
  await page.goto("/?showcase");
  await homeCards(page).nth(1).locator("[data-card]").focus();
  await settled(page);
  await pressPad(page, 3);
}

test("Home's covers glide into the rail too, though they load anew there", async ({ page }) => {
  await page.addInitScript(() => {
    const w = window as unknown as { ways: string[] };
    w.ways = [];
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (frames, options) {
      if (this.closest(".gliding") && this instanceof HTMLImageElement) w.ways.push(Object.keys((frames as Keyframe[])[0])[0]);
      return animate.call(this, frames, options);
    };
    // As on a slow device: no picture drawn this moment counts as loaded.
    const complete = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, "complete")!;
    Object.defineProperty(HTMLImageElement.prototype, "complete", { get() { return !this.closest(".home-focused") && complete.get!.call(this); } });
  });
  await openFromHome(page);
  await expect(page.locator("main .home-card.selected")).toHaveCount(1);
  await expect(page.locator(".gliding")).toHaveCount(0);
  const ways = await page.evaluate(() => (window as unknown as { ways: string[] }).ways);
  expect(ways.filter((w) => w === "transform").length).toBeGreaterThan(1);
});

test("the bumpers go from game to game without the list showing through", async ({ page }) => {
  await openFromHome(page);
  const pane = page.locator(".info-pane");
  await expect(pane).toBeVisible();
  await expect(page.locator(".gliding")).toHaveCount(0);
  await settled(page);
  const first = await pane.getAttribute("data-game-id");
  await page.evaluate(() => {
    const seen: number[] = ((window as unknown as { seen: number[] }).seen = []);
    const look = () => {
      for (const s of [".info-pane", ".info-scrim"]) { const el = document.querySelector(s); seen.push(el ? Number(getComputedStyle(el).opacity) : 0); }
      requestAnimationFrame(look);
    };
    look();
  });
  await pressPad(page, 5);
  await expect(pane).not.toHaveAttribute("data-game-id", first!);
  await page.waitForTimeout(400);
  expect(Math.min(...(await page.evaluate(() => (window as unknown as { seen: number[] }).seen)))).toBe(1);
});

test("opening a game glides its cover from the list into the rail", async ({ page }) => {
  await plugInPad(page, "Xbox Wireless Controller (STANDARD GAMEPAD Vendor: 045e Product: 0b13)");
  // Slowed down, so a busy computer draws some frames of it on the way.
  await page.addInitScript(() => {
    const animate = Element.prototype.animate;
    Element.prototype.animate = function (...args) {
      const a = animate.apply(this, args);
      a.playbackRate = 0.25;
      return a;
    };
  });
  await page.addInitScript(() => localStorage.setItem("romora-prefs", JSON.stringify({ libraryGroup: "type" })));
  await page.goto("/?showcase");
  await tab(page, "Library").click();
  await homeCards(page).nth(4).locator("[data-card]").focus();
  await settled(page);
  const cover = page.locator("main .home-card").nth(4).locator("img").first(), from = (await cover.boundingBox())!;
  // Where the gliding copy of the opened cover is on every frame.
  await page.evaluate(([x, y]) => {
    const seen: number[][] = ((window as unknown as { seen: number[][] }).seen = []);
    let copy: Element | undefined;
    const look = () => {
      copy ??= [...document.querySelectorAll(".gliding img")].find((i) => { const b = i.getBoundingClientRect(); return Math.abs(b.x - x) < 2 && Math.abs(b.y - y) < 2; });
      if (copy?.isConnected) { const b = copy.getBoundingClientRect(); seen.push([b.x, b.y]); }
      requestAnimationFrame(look);
    };
    look();
  }, [from.x, from.y]);
  await pressPad(page, 3);
  await expect(page.locator("main .home-card.selected")).toHaveCount(1);
  await expect(page.locator(".gliding")).toHaveCount(0);
  const seen = await page.evaluate(() => (window as unknown as { seen: number[][] }).seen);
  const to = (await page.locator("main .home-card.selected img").first().boundingBox())!, [x, y] = seen.at(-1)!;
  expect(Math.abs(to.x - from.x) + Math.abs(to.y - from.y)).toBeGreaterThan(50);
  expect(Math.abs(x - to.x) + Math.abs(y - to.y)).toBeLessThanOrEqual(4);
  // It was seen on its way, not only at both ends.
  expect(seen.some(([a, b]) => Math.hypot(a - from.x, b - from.y) > 20 && Math.hypot(a - to.x, b - to.y) > 20)).toBe(true);
});
