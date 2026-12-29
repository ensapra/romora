import { test, expect, tab, art, gameCard, storeEmulator, openLibrary, settled } from "./fixtures";
import type { Page } from "@playwright/test";

// Library, downloads with the way-to-play picker, game info and playing. These look at every game
// at once, so the Library groups by state here; library-groups.spec.ts covers the console folders.

test.use({ group: "state" });

test("opens on Play with only the games on this device @phone", async ({ library: page }) => {
  await expect(tab(page, "Play")).toHaveAttribute("aria-current", "page");
  await expect(art(page, "Pokémon Emerald")).toBeVisible();
  await expect(art(page, "The Legend of Zelda: The Minish Cap")).toBeVisible();
  await expect(page.locator("main").getByText("Crash Bandicoot")).toHaveCount(0);
});

test("download asks how to play, then stops at a missing BIOS with what to do", async ({ page }) => {
  // A 640 MB download: make the pretend network fast instead of waiting.
  await page.addInitScript(() => localStorage.setItem("romora-preview-speed", "50"));
  await openLibrary(page);
  await tab(page, "Library").click();
  await page.getByTitle("Download Spyro the Dragon").click();

  const picker = page.getByRole("dialog", { name: "How to play Spyro the Dragon" });
  await expect(picker).toBeVisible();
  const duck = picker.getByRole("radio", { name: /DuckStation/ });
  await expect(duck).toHaveAttribute("aria-checked", "true");
  await expect(duck).toContainText("Recommended");
  await expect(duck).toContainText("Installed");
  await picker.getByRole("button", { name: "Download game", exact: true }).click();
  await expect(picker).toBeHidden();

  // The preview has no PlayStation BIOS: setup stops and says which files and where.
  const bios = page.getByRole("dialog", { name: "BIOS needed for Spyro the Dragon" });
  await expect(bios).toBeVisible({ timeout: 20_000 });
  await expect(bios).toContainText("scph1001.bin");
  await bios.getByRole("button", { name: "Check again" }).click();
  await expect(bios).toBeVisible();
  await bios.getByRole("button", { name: "Close" }).click();
  await expect(bios).toBeHidden();
  // It stays in Library with what's missing, and the badge reopens the help.
  await tab(page, "Library").click();
  const card = page.locator("main .card").filter({ hasText: "Spyro the Dragon" });
  await expect(card).toContainText("BIOS needed");
  await card.getByText("What's missing?").click();
  await expect(bios).toBeVisible();
});

test("a game set up with its way to play starts with one click", async ({ library: page }) => {
  await tab(page, "Library").click();
  await page.getByTitle("Download Mario Kart 64").click();
  const picker = page.getByRole("dialog", { name: "How to play Mario Kart 64" });
  await expect(picker.getByRole("radio", { name: /ares/ })).toHaveAttribute("aria-checked", "true");
  await picker.getByRole("button", { name: "Download game + ares" }).click();
  await expect(art(page, "Mario Kart 64")).toBeVisible({ timeout: 25_000 });
  // Its cover says how it plays once both are here.
  const card = page.locator("main .card").filter({ hasText: "Mario Kart 64" });
  await expect(card.getByText("Emu", { exact: true })).toBeVisible();
  await art(page, "Mario Kart 64").click();
  await expect(page.getByRole("status")).toContainText("Mario Kart 64");
  await expect(page.getByRole("status")).toContainText("with ares", { timeout: 5_000 });
});

test("clicking a game that isn't set up yet opens its options instead of playing", async ({ library: page }) => {
  await tab(page, "Library").click();
  await art(page, "Super Metroid").click();
  await expect(page.getByRole("dialog", { name: "Super Metroid" })).toBeVisible();
  await expect(page.getByRole("status")).toHaveCount(0);
});

test("choosing a way to play that isn't installed downloads both", async ({ library: page }) => {
  await page.addInitScript(() => localStorage.setItem("romora-preview-speed", "50"));
  await page.reload(); // the preview is already open, and reads the speed as it loads
  await tab(page, "Library").click();
  await page.getByTitle("Download Mario Kart 64").click();
  const picker = page.getByRole("dialog", { name: "How to play Mario Kart 64" });
  await expect(picker.getByRole("radio", { name: /ares/ })).toHaveAttribute("aria-checked", "true");
  await picker.getByRole("button", { name: "Download game + ares" }).click();
  await expect(picker).toBeHidden();
  // Home lists it after both the ROM and its selected emulator finish installing.
  await tab(page, "Play").click();
  // By its button: the card shows the name as text only until its cover loads.
  await expect(gameCard(page, "Mario Kart 64")).toBeVisible({ timeout: 30_000 });
  await art(page, "Mario Kart 64").click();
  await expect(page.getByRole("status")).toContainText("with ares", { timeout: 5_000 });
});

test("cancelling the picker downloads nothing", async ({ library: page }) => {
  await tab(page, "Library").click();
  await page.getByTitle("Download Sonic the Hedgehog 2").click();
  await page.getByRole("dialog").getByRole("button", { name: "Cancel" }).click();
  await expect(page.getByRole("dialog")).toBeHidden();
  await expect(page.getByTitle("Download Sonic the Hedgehog 2")).toBeVisible();
});

test("a download half done when Romora closed resumes from its card", async ({ library: page }) => {
  await tab(page, "Library").click();
  const card = page.locator("main .card").filter({ hasText: "Crash Bandicoot" });
  await expect(card.getByTitle("Resume download")).toBeVisible();
  await card.getByTitle("Resume download").click();
  await expect(card.getByTitle("Pause download")).toBeVisible();
});

test("a game that isn't here is dimmed in colour, and its colours rise over grey as it installs", async ({ library: page }) => {
  await tab(page, "Library").click();
  const look = (el: Element) => { const { filter, opacity } = getComputedStyle(el); return { filter, opacity: +opacity }; };
  const missing = await page.locator("main .card.missing .cover > *").first().evaluate(look);
  expect(missing.filter).not.toContain("grayscale");
  expect(missing.opacity).toBeLessThan(0.7);
  // While it installs: grey under, full colour over it, and neither dimmed.
  const installing = page.locator("main .card.missing .install-art").first();
  await expect(installing.locator("> .grayscale")).toHaveCSS("filter", "grayscale(1)");
  // Once its picture has come in: until then it is swapped and fades.
  await expect.poll(() => installing.locator("> span:not(.grayscale) > *").first().evaluate(look)).toEqual({ filter: "none", opacity: 1 });
});

test("a running download pauses from its card and is cancelled in Downloads", async ({ library: page }) => {
  await tab(page, "Library").click();
  await page.getByTitle("Download Castlevania: Symphony of the Night").click();
  await page.getByRole("dialog").getByRole("button", { name: "Download game", exact: true }).click();
  const card = page.locator("main .card").filter({ hasText: "Castlevania: Symphony of the Night" });
  // (The mock queues the download a moment after the picker closes; wait until it is moving.)
  await expect(card).toContainText(/\b[1-9]\d*%/, { timeout: 15_000 });
  await card.getByTitle("Pause download").click();
  await expect(card.getByTitle("Resume download")).toBeVisible();

  await tab(page, "Downloads").click();
  const row = page.locator("main .row").filter({ hasText: "Castlevania: Symphony of the Night" });
  await expect(row.getByRole("button", { name: "Resume" })).toBeVisible();
  // Cancel asks once more, since it deletes what was downloaded.
  await row.getByRole("button", { name: "Cancel" }).click();
  await row.getByRole("button", { name: "Delete download?" }).click();
  await expect(row).toHaveCount(0);
  await tab(page, "Library").click();
  await expect(page.getByTitle("Download Castlevania: Symphony of the Night")).toBeVisible();
});

for (const [width, height, beside] of [[1280, 720, true], [960, 540, true], [620, 540, true], [412, 892, false]] as const) {
  test(`game info fits: ways to play and saves under the banner, ${width}x${height}`, async ({ library: page }) => {
    await page.setViewportSize({ width, height });
    await gameCard(page, "Pokémon Emerald").getByRole("button", { name: "Game info" }).click();
    const info = page.getByRole("dialog", { name: "Pokémon Emerald" });
    const ways = info.getByRole("region", { name: "Ways to play" }), saves = info.getByRole("region", { name: "Saves" });
    await expect(ways.getByText("mGBA")).toBeVisible();
    await expect(saves.getByRole("list", { name: "Playthroughs" })).toBeVisible();
    const box = async (l: typeof ways) => (await l.boundingBox())!;
    const [w, s, play] = [await box(ways), await box(saves), await box(info.getByRole("button", { name: "Play", exact: true }))];
    // The main action is in sight, over the first way to play.
    expect(play.y).toBeGreaterThan(0);
    expect(play.y + play.height).toBeLessThan(w.y);
    expect(w.y).toBeLessThan(height - (width > 620 ? 100 : 40));
    if (beside) {
      // Side by side, the same width, from the same line.
      expect(Math.abs(w.y - s.y)).toBeLessThan(2);
      expect(Math.abs(w.width - s.width)).toBeLessThan(2);
      expect(s.x).toBeGreaterThan(w.x + w.width);
    } else expect(s.y).toBeGreaterThan(w.y + w.height);
    // The name isn't cut off, and nothing makes the page scroll sideways.
    expect(await info.evaluate((el) => el.scrollWidth - el.clientWidth)).toBe(0);
    const name = info.locator(".bar .name");
    await expect(name).toHaveCSS("opacity", "0");
    await info.evaluate((el) => el.scrollTo(0, el.scrollHeight));
    await expect(name).toHaveCSS("opacity", "1");
  });
}

test("game info shows details and plays the game until it closes", async ({ library: page }) => {
  const game = gameCard(page, "Pokémon Emerald");
  await game.getByRole("button", { name: "Game info" }).click();

  const info = page.getByRole("dialog", { name: "Pokémon Emerald" });
  await expect(info).toBeVisible();
  await expect(info.getByText("Played", { exact: true })).toBeVisible();
  await expect(info.getByRole("region", { name: "Ways to play" }).getByText("mGBA")).toBeVisible();
  await info.getByRole("button", { name: "Play", exact: true }).click();
  await expect(info).toBeHidden();

  // The playing banner; an achievement toast can show beside it while the game runs.
  const status = page.getByRole("status").filter({ hasText: "Pokémon Emerald" });
  await expect(status).toContainText("Pokémon Emerald");
  await expect(status).toContainText("Playing with mGBA", { timeout: 5_000 });
  // The mock game closes after a few seconds; saves sync and the banner goes away.
  await expect(status).toBeHidden({ timeout: 15_000 });
});

test("remove from device asks first, then dims the game", async ({ library: page }) => {
  await tab(page, "Library").click();
  const game = page.locator("main .card").filter({ hasText: "The Legend of Zelda: The Minish Cap" });
  await game.getByRole("button", { name: "Remove from this device" }).click();
  await game.getByRole("button", { name: "Keep" }).click();
  await expect(art(page, "The Legend of Zelda: The Minish Cap")).toBeVisible();
  await game.getByRole("button", { name: "Remove from this device" }).click();
  await game.getByRole("button", { name: "Remove", exact: true }).click();
  await expect(page.getByTitle("Download The Legend of Zelda: The Minish Cap")).toBeVisible();
});

test("global search finds a game from any tab and opens its info", async ({ library: page }) => {
  await tab(page, "Store").click();
  await page.keyboard.press("Control+k");
  const search = page.getByRole("dialog", { name: "Search" });
  await expect(search).toBeVisible();
  await search.getByRole("searchbox").fill("mario kat"); // one typo is forgiven
  // The game, not its port (Mario Kart 64: Recompiled).
  await search.getByRole("button", { name: /Mario Kart 64/ }).filter({ hasNotText: "Recompiled" }).click();
  await expect(page.getByRole("dialog", { name: "Mario Kart 64" })).toBeVisible();
});

test("global search by console name, closed with Esc", async ({ library: page }) => {
  await page.getByRole("button", { name: "Search games, ports and emulators" }).click();
  const search = page.getByRole("dialog", { name: "Search" });
  await search.getByRole("searchbox").fill("ps1");
  await expect(search.getByRole("button", { name: /Crash Bandicoot/ })).toBeVisible();
  await expect(search.getByRole("button", { name: /Pokémon Emerald/ })).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(search).toBeHidden();
});

test("a favourite ranks first and clicking a way to play picks it", async ({ library: page }) => {
  const openInfo = async () => {
    await gameCard(page, "Pokémon Emerald").getByRole("button", { name: "Game info" }).click();
    const ways = page.getByRole("dialog", { name: "Pokémon Emerald" }).getByRole("region", { name: "Ways to play" });
    await expect(ways).toBeVisible();
    return ways.getByRole("listitem");
  };
  let rows = await openInfo();
  await expect(rows.first()).toContainText("mGBA");
  await expect(rows.first().getByRole("button", { name: "Play with mGBA" })).toHaveAttribute("aria-pressed", "true");
  const ares = rows.filter({ hasText: "ares" });
  await ares.getByRole("button", { name: "Favourite" }).click();
  await expect(ares.getByRole("button", { name: "Favourite" })).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("dialog").getByRole("button", { name: "Back to games" }).click();

  rows = await openInfo();
  await expect(rows.first()).toContainText("ares");
  await expect(rows.first()).toContainText("Your pick");
  await expect(rows.first().getByRole("button", { name: "Favourite" })).toHaveAttribute("aria-pressed", "true");
  // mGBA stays selected even when the favourite moves first; choosing ares changes it.
  await expect(rows.first().getByRole("button", { name: "Play with ares" })).toHaveAttribute("aria-pressed", "false");
  await rows.filter({ hasText: "ares" }).getByRole("button", { name: "Play with ares" }).click();
  await expect(rows.filter({ hasText: "ares" }).getByRole("button", { name: "Play with ares" })).toHaveAttribute("aria-pressed", "true");
});

test("the controller brings a tile in a Store row past the faded edge into view", async ({ library: page }) => {
  // The Popular row is long enough to scroll; it starts hidden, so turn it on first.
  await page.evaluate(() => {
    const prefs = JSON.parse(localStorage.getItem("romora-prefs") ?? "{}");
    prefs.storeSections = [{ id: "popular", on: true }, { id: "featured", on: true }, { id: "forYou", on: true }, { id: "new", on: false }, { id: "consoles", on: true }];
    localStorage.setItem("romora-prefs", JSON.stringify(prefs));
  });
  await page.reload();
  await tab(page, "Store").click();
  const row = page.getByRole("navigation", { name: "Popular" });
  // More consoles than fit: the row scrolls.
  await expect(row.getByRole("button", { name: "Scroll right" })).toHaveCount(0);
  await expect(page.getByRole("region", { name: "Popular" }).getByRole("button", { name: "Scroll right" })).toBeVisible();
  await row.getByRole("button").first().focus();
  const last = row.getByRole("button").last();
  for (let i = 0; i < 30 && !(await last.evaluate((el) => el === document.activeElement)); i++) {
    await page.keyboard.press("ArrowRight");
    // The focused chip always ends up fully inside the row, clear of the arrow buttons.
    await expect
      .poll(() =>
        page.evaluate(() => {
          const el = document.activeElement as HTMLElement;
          const row = el.parentElement!;
          const r = el.getBoundingClientRect();
          const box = row.getBoundingClientRect();
          const arrow = row.parentElement!.querySelector(".arrow.end")?.getBoundingClientRect();
          return row.getAttribute("aria-label") === "Popular" && r.left >= box.left && r.right <= (arrow?.left ?? box.right);
        }),
      )
      .toBe(true);
  }
  await expect(last).toBeFocused();
});

test("the game's info lists each playthrough, and one drops down its saves to pick from", async ({ library: page }) => {
  await gameCard(page, "Pokémon Emerald").getByRole("button", { name: "Game info" }).click();
  const saves = page.getByRole("dialog", { name: "Pokémon Emerald" }).getByRole("region", { name: "Saves" });
  const play = saves.getByRole("listitem", { name: "default" });
  await expect(play).toContainText(/Last save .*In use/);
  // Its saves stay hidden until the row is opened.
  await expect(saves.getByRole("list", { name: "Saves of default" })).toHaveCount(0);
  await play.getByRole("button", { name: "Show saves of default" }).click();
  const others = saves.getByRole("list", { name: "Saves of default" }).getByRole("listitem");
  await expect(others.filter({ hasText: "Backup from" }).first()).toBeVisible();
  // The playthrough tells when the save in use was made, not when RomM got it (an hour ago here).
  const when = (await others.filter({ has: page.locator('[aria-pressed="true"]') }).locator(".muted").innerText()).split(" · ")[0];
  expect(when).toMatch(/ago$/);
  await expect(play.locator(".head")).toContainText(`Last save ${when}`);
  await others.filter({ hasNotText: "Backup from" }).getByRole("button", { name: /^Use bizhawk_\d{8}_\d{4}$/ }).click();
  await expect(others.getByRole("button", { name: /^bizhawk_\d{8}_\d{4}, in use$/ })).toHaveAttribute("aria-pressed", "true", { timeout: 5_000 });
  await expect(others.getByRole("button", { name: /^Use mgba_\d{8}_\d{4}$/ }).first()).toBeVisible();
});

test("pressing Play twice while the save is checked starts the game once @phone", async ({ library: page }) => {
  await art(page, "Pokémon Emerald").dblclick();
  await expect(page.getByRole("status").filter({ hasText: "Playing with mGBA" })).toBeVisible({ timeout: 5_000 });
  // Looked at once: the notice goes away by itself, so waiting for none would always pass.
  expect(await page.getByText(/Could not play|already running/).count()).toBe(0);
});

test("a save changed here and on RomM is asked about before Play", async ({ library: page }) => {
  await page.evaluate(() => localStorage.setItem("romora-preview-conflict", "1"));
  await page.reload();
  await gameCard(page, "Pokémon Emerald").getByRole("button", { name: "Game info" }).click();
  await page.getByRole("dialog", { name: "Pokémon Emerald" }).getByRole("button", { name: "Play", exact: true }).click();

  const ask = page.getByRole("dialog", { name: "Which Pokémon Emerald save do you keep?" });
  await expect(ask).toBeVisible();
  // Stop: nothing starts and nothing is decided.
  await ask.getByRole("button", { name: "Stop" }).click();
  await expect(ask).toBeHidden();
  await expect(page.getByRole("status").filter({ hasText: "Playing with" })).toHaveCount(0);

  await art(page, "Pokémon Emerald").click();
  await ask.getByRole("radio", { name: /Keep RomM's/ }).click();
  await ask.getByRole("button", { name: "Keep and play" }).click();
  await expect(ask).toBeHidden();
  await expect(page.getByRole("status").filter({ hasText: "Pokémon Emerald" })).toContainText("Playing with", { timeout: 5_000 });
});

test("the game's info creates and switches playthroughs", async ({ library: page }) => {
  await gameCard(page, "Pokémon Emerald").getByRole("button", { name: "Game info" }).click();
  const saves = page.getByRole("dialog", { name: "Pokémon Emerald" }).getByRole("region", { name: "Saves" });
  await expect(saves.getByRole("listitem", { name: "default" })).toContainText("In use");
  await saves.getByRole("button", { name: "+ New playthrough" }).click();
  await saves.getByRole("textbox", { name: "New playthrough name" }).fill("100% run");
  await saves.getByRole("button", { name: "Create" }).click();
  const run = saves.getByRole("listitem", { name: "100% run" });
  await expect(run).toContainText("In use", { timeout: 5_000 });
  await expect(run).toContainText("No save yet");
  await saves.getByRole("listitem", { name: "default" }).getByRole("button", { name: "Use default" }).click();
  await expect(saves.getByRole("listitem", { name: "default" })).toContainText("In use", { timeout: 5_000 });
  await expect(run.getByRole("button", { name: "Use 100% run" })).toBeVisible();
});

const savesOf = async (page: Page, game: string) => {
  await gameCard(page, game).getByRole("button", { name: "Game info" }).click();
  return page.getByRole("dialog", { name: game }).getByRole("region", { name: "Saves" });
};

test("another playthrough is made, picked and opened by touch @phone", async ({ library: page }) => {
  const saves = await savesOf(page, "Pokémon Emerald");
  await saves.getByRole("button", { name: "+ New playthrough" }).click();
  await saves.getByRole("textbox", { name: "New playthrough name" }).fill("Nuzlocke");
  await saves.getByRole("button", { name: "Create" }).click();
  await expect(saves.getByRole("listitem", { name: "Nuzlocke" })).toContainText("In use", { timeout: 5_000 });
  const old = saves.getByRole("listitem", { name: "default" });
  // Everything to press is big enough for a finger on a phone.
  if (page.viewportSize()!.width <= 600) {
    for (const b of [old.getByRole("button", { name: "Use default" }), old.getByRole("button", { name: "Show saves of default" })]) {
      const box = (await b.boundingBox())!;
      expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(40);
    }
  }
  await old.getByRole("button", { name: "Show saves of default" }).click();
  await expect(saves.getByRole("list", { name: "Saves of default" }).getByRole("listitem")).toHaveCount(1);
  await old.getByRole("button", { name: "Use default", exact: true }).click();
  await expect(old).toContainText("In use", { timeout: 5_000 });
  await expect(saves.getByRole("listitem", { name: "Nuzlocke" }).getByRole("button", { name: "Use Nuzlocke" })).toBeEnabled();
});

test("a slow answer from before a switch doesn't undo the playthrough picked", async ({ library: page }) => {
  const saves = await savesOf(page, "Pokémon Emerald");
  await expect(saves.getByRole("listitem", { name: "default" })).toContainText("In use");
  const slow = (v?: string) => page.evaluate((v) => (v && localStorage.setItem("romora-preview-playthroughs", v), localStorage.getItem("romora-preview-playthroughs")), v);
  await slow("slow");
  // Romora coming back to the front looks at RomM again; that answer is on its way during the switch.
  await expect.poll(async () => (await page.evaluate(() => void window.dispatchEvent(new Event("focus"))), await slow()), { timeout: 10_000 }).toBe("taken");
  await saves.getByRole("button", { name: "+ New playthrough" }).click();
  await saves.getByRole("textbox", { name: "New playthrough name" }).fill("Second run");
  await saves.getByRole("button", { name: "Create" }).click();
  const run = saves.getByRole("listitem", { name: "Second run" });
  await expect(run).toContainText("In use", { timeout: 5_000 });
  await page.waitForTimeout(3_000);
  await expect(run).toContainText("In use");
});

test("playthroughs RomM can't give now are explained, not hidden", async ({ library: page }) => {
  const set = (v: string) => page.evaluate((v) => localStorage.setItem("romora-preview-playthroughs", v), v);
  await set("history");
  const saves = await savesOf(page, "Pokémon Emerald");
  const play = saves.getByRole("listitem", { name: "default" });
  await expect(play).toContainText("In use");
  await expect(play).toContainText("RomM answered 500");
  // RomM stops answering: the list stays, with the reason.
  await set("all");
  await page.evaluate(() => void window.dispatchEvent(new Event("focus")));
  await expect(saves.getByRole("alert")).toContainText("RomM didn't answer in time", { timeout: 5_000 });
  await expect(play).toContainText("In use");
  await expect(saves.getByRole("button", { name: "+ New playthrough" })).toBeVisible();
});

test("a local save stays selectable when playthroughs are unavailable", async ({ library: page }) => {
  await page.evaluate(() => localStorage.setItem("romora-preview-no-playthroughs", "1"));
  await page.reload();
  await gameCard(page, "Pokémon Emerald").getByRole("button", { name: "Game info" }).click();
  const saves = page.getByRole("dialog", { name: "Pokémon Emerald" }).getByRole("region", { name: "Saves" });
  const play = saves.getByRole("listitem", { name: "This device" });
  await expect(play).toContainText("In use");
  await expect(saves.getByRole("button", { name: "+ New playthrough" })).toHaveCount(0);
  await play.getByRole("button", { name: "Show saves of This device" }).click();
  const others = saves.getByRole("list", { name: "Saves of This device" }).getByRole("listitem");
  await others.filter({ hasNotText: "Backup from" }).getByRole("button", { name: /^Use bizhawk_\d{8}_\d{4}$/ }).click();
  await expect(others.getByRole("button", { name: /^bizhawk_\d{8}_\d{4}, in use$/ })).toHaveAttribute("aria-pressed", "true", { timeout: 5_000 });
});

test("an install starting and ending never moves the game's title or its button", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.addInitScript(() => {
    localStorage.setItem("romora-prefs", JSON.stringify({ libraryGroup: "type" }));
    localStorage.setItem("romora-preview-speed", "2400");
  });
  await page.goto("/?showcase&plainart");
  await tab(page, "Library").click();
  await page.locator("main").getByRole("button", { name: /^Download The Legend of Zelda: The Wind Waker HD/ }).first().click({ button: "right" });
  const pane = page.locator(".info-pane");
  await expect(pane).toBeVisible();
  await settled(page);
  const where = async () => Promise.all([pane.locator("h2"), pane.locator(".heading [data-primary]")].map(async (l) => {
    const b = (await l.boundingBox())!;
    return [b.x, b.y, b.width, b.height].map(Math.round);
  }));
  const before = await where();
  await pane.locator("[data-primary]").click();
  await page.locator("[data-chosen]").waitFor();
  await page.getByRole("dialog").getByRole("button", { name: /^Download/ }).last().click();
  await expect(pane.locator(".doing")).toBeVisible();
  await settled(page);
  expect(await where()).toEqual(before);
  await expect(pane.locator(".doing")).toHaveCount(0, { timeout: 25_000 });
  expect(await where()).toEqual(before);
});
