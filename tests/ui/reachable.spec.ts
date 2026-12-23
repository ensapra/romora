import type { Page } from "@playwright/test";
import { test, expect, openLibrary, settled, tab } from "./fixtures";

// Every control that shows can be reached with the four directions, on every main screen: starting
// from what has focus, follow Up, Down, Left and Right from each item found until nothing new turns up.
// The arrow keys go through the same code as a controller's d-pad (src/lib/input).

async function unreachable(page: Page): Promise<string[]> {
  await settled(page);
  await page.waitForTimeout(400); // what the screen loads after it opens
  return page.evaluate(async () => {
    const name = (el: Element) => `${el.tagName.toLowerCase()}.${el.classList[0]} "${(el.getAttribute("aria-label") ?? el.textContent ?? "").replace(/\s+/g, " ").trim().slice(0, 50)}"`;
    const scopes = document.querySelectorAll("[data-nav-scope]");
    const root = scopes[scopes.length - 1] ?? document.body;
    const all = () =>
      [...root.querySelectorAll<HTMLElement>('button, input, select, textarea, a[href], summary, [tabindex="0"]')].filter((el) => {
        const r = el.getBoundingClientRect();
        // Left out on purpose: what the mouse has a second way to, and a pop-up that comes and goes.
        return r.width && r.height && getComputedStyle(el).visibility !== "hidden" && !el.matches(':disabled, [tabindex="-1"], [data-nav-skip]') && !el.closest("[inert], [data-nav-notices]");
      });
    const press = (key: string) => window.dispatchEvent(new KeyboardEvent("keydown", { key, cancelable: true }));
    if (!root.contains(document.activeElement) || document.activeElement === document.body) press("ArrowDown");
    await new Promise((r) => setTimeout(r, 300));
    const found = new Set<Element>();
    const queue = [document.activeElement as HTMLElement];
    while (queue.length) {
      const from = queue.pop()!;
      if (found.has(from)) continue;
      found.add(from);
      // Left and Right change these rather than leave them.
      const sideways = !from.matches('select, input[type="range"], input[type="number"], .carousel *');
      for (const key of sideways ? ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"] : ["ArrowUp", "ArrowDown"]) {
        from.focus();
        press(key);
        const to = document.activeElement as HTMLElement;
        if (!found.has(to)) queue.push(to);
      }
    }
    const missed = all().filter((el) => !found.has(el)).map(name);
    return found.size < Math.min(2, all().length) ? ["nothing moved", ...missed] : missed;
  });
}
const check = async (page: Page, screen: string) => expect.soft(await unreachable(page), `out of reach on ${screen}`).toEqual([]);

test("on every tab, and inside a console @phone", async ({ library: page }) => {
  test.setTimeout(120_000);
  await check(page, "Home");
  await tab(page, "Library").click();
  await check(page, "Library");
  await page.locator("main .folder").nth(1).click();
  await check(page, "a console in the Library");
  await tab(page, "Store").click();
  await check(page, "Store");
  await page.locator("main .folder").nth(2).click();
  await check(page, "a console in the Store");
  await tab(page, "Downloads").click();
  await check(page, "Downloads");
});

test("in a game's and a port's info, the way to play, and Search @phone", async ({ library: page }) => {
  test.setTimeout(120_000);
  await page.locator("main [data-card]").first().click({ button: "right" });
  await expect(page.locator(".info-pane")).toBeVisible();
  await check(page, "a game's info");
  await page.keyboard.press("Escape");
  await expect(page.locator(".info-pane")).toHaveCount(0);
  await page.keyboard.press("Control+k");
  await page.keyboard.type("zelda");
  await expect(page.locator("[data-result]").first()).toBeVisible();
  await check(page, "Search");
  await page.keyboard.press("Escape");

  await tab(page, "Library").click();
  await page.locator("main .folder").filter({ hasText: "PlayStation" }).click();
  await page.locator('main button[aria-label^="Download "]').first().click();
  await expect(page.getByRole("dialog", { name: /^How to play/ }).locator("[data-chosen]")).toBeVisible();
  await check(page, "the way to play");
  await page.keyboard.press("Escape");

  await tab(page, "Store").click();
  await page.locator("main .store-row [data-card]").first().click();
  await expect(page.locator(".info-pane")).toBeVisible();
  await check(page, "a port's info");
});

test("in every section of Settings @phone", async ({ library: page }) => {
  test.setTimeout(180_000);
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  const list = page.getByRole("navigation", { name: "Settings sections" });
  await expect(list.getByRole("button").first()).toBeVisible();
  const phone = (page.viewportSize()?.width ?? 1280) <= 600;
  for (const name of await list.locator("button.page").allInnerTexts()) {
    await list.locator("button.page").filter({ hasText: name.replace(/\W+$/, "") }).first().click();
    await check(page, `Settings: ${name}`);
    if (phone) await page.getByRole("button", { name: "All settings" }).click();
  }
});

test("in Welcome @phone", async ({ page }) => {
  await page.goto("/?plainart");
  await check(page, "the first question");
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByPlaceholder(/romm.example.com/).fill("romm.example.com");
  await check(page, "the address");
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByPlaceholder("Username").fill("player");
  await page.getByPlaceholder("Password").fill("secret");
  await check(page, "signing in");
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page.getByRole("button", { name: "Finish" })).toBeVisible();
  await check(page, "the folders");
});
