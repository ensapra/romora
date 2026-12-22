import { test, expect, tab, art, gameCard, storeEmulator, openLibrary } from "./fixtures";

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

test("game info shows details and plays the game until it closes", async ({ library: page }) => {
  const game = gameCard(page, "Pokémon Emerald");
  await game.getByRole("button", { name: "Game info" }).click();

  const info = page.getByRole("dialog", { name: "Pokémon Emerald" });
  await expect(info).toBeVisible();
  await expect(info.getByText("Play time", { exact: true })).toBeVisible();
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

test("remove from device asks first, then greys the game out", async ({ library: page }) => {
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

test("the game's info lists its saves and backups, and another save can be put in use", async ({ library: page }) => {
  await gameCard(page, "Pokémon Emerald").getByRole("button", { name: "Game info" }).click();
  const saves = page.getByRole("dialog", { name: "Pokémon Emerald" }).getByRole("region", { name: "Saves" });
  await expect(saves.getByRole("button", { name: /^mgba_\d{8}_\d{4} SAV, in use$/ })).toHaveAttribute("aria-pressed", "true");
  const context = saves.getByLabel("Current save and upload destination");
  await expect(context).toContainText("Upload destination: “default” on RomM");
  // Backups stay hidden until asked for.
  await expect(saves.getByRole("button", { name: "Restore" })).toHaveCount(0);
  await saves.getByRole("button", { name: /Show backups/ }).click();
  await expect(saves.getByRole("button", { name: "Restore" }).first()).toBeVisible();
  await saves.getByRole("button", { name: /^Use bizhawk_\d{8}_\d{4} SAVERAM$/ }).click();
  await expect(saves.getByRole("button", { name: /^bizhawk_\d{8}_\d{4} SAVERAM, in use$/ })).toHaveAttribute("aria-pressed", "true", { timeout: 5_000 });
  await expect(context).toContainText(/Starting save: bizhawk_/);
  await expect(context).toContainText("Upload destination: “default” on RomM");
  await expect(saves.getByRole("button", { name: /^Use mgba_\d{8}_\d{4} SAV$/ })).toBeVisible();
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

test("the game's info groups saves by channel and creates and switches channels", async ({ library: page }) => {
  await gameCard(page, "Pokémon Emerald").getByRole("button", { name: "Game info" }).click();
  const saves = page.getByRole("dialog", { name: "Pokémon Emerald" }).getByRole("region", { name: "Saves" });
  await saves.locator("summary").filter({ hasText: "Playthroughs" }).click();
  const context = saves.getByLabel("Current save and upload destination");
  await expect(context).toContainText("Playthrough: default");
  await expect(context).toContainText("Upload destination: “default” on RomM");
  const plays = saves.getByRole("list", { name: "Playthroughs" });
  await expect(plays.getByRole("button", { name: "default, playing" })).toHaveAttribute("aria-pressed", "true");
  await saves.getByRole("textbox", { name: "New playthrough name" }).fill("100% run");
  await expect(saves.getByRole("list", { name: "default saves" })).toContainText(/mgba_\d{8}_\d{4}/);
  await expect(saves.getByRole("list", { name: "default saves" })).toContainText("Current");
  await saves.getByRole("button", { name: "Create playthrough" }).click();
  await expect(plays.getByRole("button", { name: "100% run, playing" })).toHaveAttribute("aria-pressed", "true");
  await expect(plays.getByRole("button", { name: "100% run, playing" })).toContainText("No save yet");
  await expect(context).toContainText("Upload destination: “100% run” on RomM");
  await expect(saves.getByRole("list", { name: "default saves" })).toContainText(/mgba_\d{8}_\d{4}/);
  await plays.getByRole("button", { name: "Play default" }).click();
  await expect(plays.getByRole("button", { name: "default, playing" })).toHaveAttribute("aria-pressed", "true");
});


test("a local save stays selectable when playthroughs are unavailable", async ({ library: page }) => {
  await page.evaluate(() => localStorage.setItem("romora-preview-no-playthroughs", "1"));
  await page.reload();
  await gameCard(page, "Pokémon Emerald").getByRole("button", { name: "Game info" }).click();
  const saves = page.getByRole("dialog", { name: "Pokémon Emerald" }).getByRole("region", { name: "Saves" });
  const context = saves.getByLabel("Current save and upload destination");
  await expect(context).toContainText("Playthrough: Local saves");
  await expect(context).toContainText("No playthrough is active");
  await saves.getByRole("button", { name: /^Use bizhawk_\d{8}_\d{4} SAVERAM$/ }).click();
  await expect(context).toContainText(/Starting save: bizhawk_/);
  await expect(saves.getByRole("button", { name: /^bizhawk_\d{8}_\d{4} SAVERAM, in use$/ })).toHaveAttribute("aria-pressed", "true");
  await expect(context).toContainText("No playthrough is active");
});
