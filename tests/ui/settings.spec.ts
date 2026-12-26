import { test, expect, choose } from "./fixtures";
import type { Page } from "@playwright/test";

// Settings screen: sections, appearance, storage folders, GitHub sign-in, switching library.

async function openSettings(page: Page, section: string) {
  await page.getByRole("button", { name: "Settings" }).click();
  await openSettingsSection(page, section);
}

/** Another section, with Settings already open (on a phone, through the section list). */
async function openSettingsSection(page: Page, section: string) {
  const back = page.getByRole("button", { name: "All settings" });
  if (await back.isVisible()) await back.click();
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: section, exact: true }).click();
  await expect(page.locator(".settings h2").last()).toHaveText(section);
}

test("theme and grid settings apply at once and survive a restart @phone", async ({ library: page }) => {
  await openSettings(page, "Appearance");
  await choose(page, "Theme", "Light");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await choose(page, "Title", "No");
  const titleSelect = page.getByRole("combobox", { name: "Title", exact: true });
  if (await titleSelect.isVisible()) await expect(titleSelect).toHaveValue("never");
  else await expect(page.getByRole("radiogroup", { name: "Title", exact: true }).getByRole("radio", { name: "No", exact: true })).toHaveAttribute("aria-checked", "true");
  await page.getByRole("button", { name: "Done" }).click();
  await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: "Library" }).click();
  await expect(page.locator("main .name").and(page.locator(":not(.app-tile *)"))).toHaveCount(0);

  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await page.getByRole("navigation", { name: "Sections" }).getByRole("button", { name: "Library" }).click();
  await expect(page.locator("main [data-card]").first()).toBeVisible();
  await expect(page.locator("main .name").and(page.locator(":not(.app-tile *)"))).toHaveCount(0);
});

test("Home customization choices persist", async ({ library: page }) => {
  await openSettings(page, "Appearance");
  const shape = page.getByRole("radiogroup", { name: "Artwork shape" });
  await shape.getByRole("radio", { name: "Square" }).click();
  const title = page.getByRole("radiogroup", { name: "Title" });
  await title.getByRole("radio", { name: "On hover" }).click();
  const consoleSetting = page.getByRole("radiogroup", { name: "Console" });
  await consoleSetting.getByRole("radio", { name: "No" }).click();
  const tag = page.getByRole("radiogroup", { name: "Port / Emulator" });
  await tag.getByRole("radio", { name: "Always" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  await page.reload();
  await openSettings(page, "Appearance");
  await expect(shape.getByRole("radio", { name: "Square" })).toHaveAttribute("aria-checked", "true");
  await expect(title.getByRole("radio", { name: "On hover" })).toHaveAttribute("aria-checked", "true");
  await expect(consoleSetting.getByRole("radio", { name: "No" })).toHaveAttribute("aria-checked", "true");
  await expect(tag.getByRole("radio", { name: "Always" })).toHaveAttribute("aria-checked", "true");
});

test("button icons setting", async ({ library: page }) => {
  await openSettings(page, "Appearance");
  const layouts = page.getByRole("radiogroup", { name: "Button icons" });
  await expect(layouts.getByRole("radio", { name: "Auto" })).toHaveAttribute("aria-checked", "true");
  await layouts.getByRole("radio", { name: "PlayStation" }).click();
  await expect(layouts.getByRole("radio", { name: "PlayStation" })).toHaveAttribute("aria-checked", "true");
});

test("game window setting, on computers only @phone", async ({ library: page }, info) => {
  await openSettings(page, "Appearance");
  const modes = page.getByRole("radiogroup", { name: "Game window" });
  if (info.project.name === "phone") {
    // Android hands games to other apps, which decide for themselves.
    await expect(modes).toHaveCount(0);
    return;
  }
  await expect(modes.getByRole("radio", { name: "Fullscreen" })).toHaveAttribute("aria-checked", "true");
  await modes.getByRole("radio", { name: "Windowed" }).click();
  await expect(modes.getByRole("radio", { name: "Windowed" })).toHaveAttribute("aria-checked", "true");
  await expect(modes.getByRole("radio", { name: "Windowed" })).toHaveAttribute("title", "Games open in a normal window.");
});

test("moving the RomM downloads folder asks first, shows progress and lists files kept back @phone", async ({ library: page }) => {
  await openSettings(page, "Library");
  const games = page.locator(".folder").filter({ has: page.locator(".name").filter({ hasText: /^Games/ }) });
  await expect(games.locator(".path")).toContainText(/roms$/i);
  await games.getByRole("button", { name: "Change" }).click();
  await expect(games.getByText("Nothing already in the new folder is replaced or deleted.", { exact: false })).toBeVisible();
  await games.getByRole("button", { name: "Move files" }).click();
  await expect(games.getByRole("progressbar")).toBeVisible();
  await expect(games.getByText(/stayed in the old folder/)).toBeVisible({ timeout: 5_000 });
  await expect(games).toContainText("D:\\Games\\ROMs");
  await expect(games.getByRole("button", { name: "Default" })).toBeVisible();
});

test("GitHub sign-in shows the device code, then the account, and signs out", async ({ library: page }) => {
  await openSettings(page, "Sync");
  await page.getByRole("button", { name: "Sign in with GitHub" }).click();
  await expect(page.getByText("R0M0-RA42")).toBeVisible();
  await expect(page.getByText("preview-player")).toBeVisible({ timeout: 15_000 });
  await page.getByRole("button", { name: "Sign out of GitHub" }).click();
  await expect(page.getByRole("button", { name: "Sign in with GitHub" })).toBeVisible();
});

test("About shows the version; Downloads holds updates and the queue's limits", async ({ library: page }) => {
  await openSettings(page, "About");
  await expect(page.locator(".settings")).toContainText("preview");
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Downloads", exact: true }).click();
  await expect(page.getByRole("button", { name: "Check for updates" })).toBeDisabled();
  const auto = page.getByRole("switch", { name: /Update automatically/ });
  await expect(auto).toHaveAttribute("aria-checked", "true");
  await auto.click();
  await expect(auto).toHaveAttribute("aria-checked", "false");
  const atOnce = page.getByRole("spinbutton", { name: "Downloads at the same time" });
  await expect(atOnce).toHaveValue("2");
  await atOnce.fill("12");
  await atOnce.press("Tab");
  await expect(atOnce).toHaveValue("8");
});

// Sources become Addons with the new backend; this comes back as "removing the last games
// Addon returns to the welcome screen" once RomM and folders are real Addons.
test.fixme("removing the last source returns to the welcome screen", async () => {});

test("the artwork cache can be cleared from the Library settings", async ({ library: page }) => {
  await openSettings(page, "Library");
  await page.getByRole("button", { name: "Clear artwork cache" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Cleared 4.2 MB" })).toBeVisible();
});

test("on a phone, Settings opens on the section list and each section has a way back @phone", async ({ library: page }) => {
  test.skip((page.viewportSize()?.width ?? 1280) > 600, "phone layout only");
  await page.getByRole("button", { name: "Settings" }).click();
  const sections = page.getByRole("navigation", { name: "Settings sections" });
  await expect(sections.getByRole("group", { name: "Settings" })).toBeVisible();
  await sections.getByRole("button", { name: "Library", exact: true }).click();
  await expect(sections).toBeHidden();
  await expect(page.locator(".settings h2").last()).toHaveText("Library");
  const group = page.getByRole("combobox", { name: "Group games by" });
  await expect(group).toBeVisible();
  await expect(group.locator("option").first()).toHaveText("Console");
  await expect(group.locator("option").last()).toHaveText("A–Z");
  await page.getByRole("button", { name: "All settings" }).click();
  await expect(sections).toBeVisible();
  await sections.getByRole("button", { name: "Done" }).click();
  await expect(page.locator(".settings")).toHaveCount(0);
});

test("Addons: one line each with a switch, its own settings page and Remove @phone", async ({ library: page }, testInfo) => {
  await openSettings(page, "Addons");
  // Every Addon shows, the defaults included, each with its description under its name.
  for (const name of ["Romora", "ES-DE", "retrobios BIOS list", "App icons", "libretro thumbnails", "Quiver", "RecompLauncher"]) {
    await expect(page.locator(".addon-name", { hasText: name }).first()).toBeVisible();
  }
  await expect(page.locator(".addon-line", { hasText: "ES-DE" }).locator(".addon-sub")).toContainText("launch arguments");
  // RomM has its own section, never in this list.
  await expect(page.locator(".addon-name", { hasText: "RomM" })).toHaveCount(0);
  await expect(page.getByText("Couldn't refresh")).toBeVisible();
  // Any Addon switches off and can be removed, the defaults too.
  const libretro = page.getByRole("switch", { name: "Use libretro thumbnails" });
  await libretro.click();
  await expect(libretro).toHaveAttribute("aria-checked", "false");
  await expect(page.getByRole("button", { name: "Remove libretro thumbnails" })).toBeVisible();
  await page.getByRole("button", { name: "Remove ES-DE" }).click();
  await page.getByRole("button", { name: "Remove?" }).click();
  await expect(page.getByRole("switch", { name: "Use ES-DE" })).toHaveCount(0);
  // Removing: the first tap arms it, the second removes.
  await page.getByRole("button", { name: "Remove Quiver" }).click();
  await page.getByRole("button", { name: "Remove?" }).click();
  await expect(page.getByRole("switch", { name: "Use Quiver" })).toHaveCount(0);
  // Wallpaper sources are bundled; their credentials live on their own settings page.
  const more = page.locator("section", { has: page.getByRole("heading", { name: "More Addons" }) });
  await expect(more.getByText("Can't add")).toBeVisible();
  await expect(more.locator(".addon-name", { hasText: "Future source" })).toHaveText("Future source · Can't add");
  await openSettingsSection(page, "SteamGridDB");
  await expect(page.locator(".settings h2").last()).toHaveText("SteamGridDB");
  await page.getByRole("button", { name: "Check", exact: true }).click();
  await expect(page.getByText("Fill in API key first")).toBeVisible();
  await page.getByLabel("API key").fill("secret");
  await page.getByLabel("API key").press("Tab");
  await page.getByRole("button", { name: "Check", exact: true }).click();
  await expect(page.getByText("Connected: wallpaper source is ready", { exact: true })).toBeVisible();
  // The + asks for an Addon's address.
  await openSettingsSection(page, "Addons");
  await page.locator(".title-add").click();
  await page.getByLabel("Addon address").fill("someone/romora-homebrew");
  await page.getByRole("button", { name: "Check", exact: true }).click();
  const preview = page.locator(".addon", { hasText: "Reads example.org" });
  await preview.getByRole("button", { name: "Add", exact: true }).click();
  await expect(page.locator(".addon-name", { hasText: "romora-homebrew" })).toBeVisible();
  // Or, on a computer, an Addon folder or .zip on it.
  if (testInfo.project.name === "phone") return;
  await page.locator(".title-add").click();
  await page.getByRole("button", { name: "From a file" }).click();
  await expect(page.locator(".addon", { hasText: "my-addon" })).toBeVisible();
});

test("RomM: its own section signs in and says how the connection went @phone", async ({ library: page }) => {
  await openSettings(page, "RomM");
  await expect(page.getByLabel("Server address")).toHaveValue("https://romm.home.lan");
  await page.getByRole("button", { name: "Connect and verify" }).click();
  await expect(page.getByText(/Connected to romm\.home\.lan · RomM 4\.4, signed in as pau/)).toBeVisible({ timeout: 5_000 });
  await expect(page.getByText(/Saves and backups stay in your selected local saves folder/)).toBeVisible();
  await expect(page.getByRole("switch", { name: "Sync saves automatically" })).toHaveCount(0);
});

test("RomM disconnect can be confirmed, persists, and allows reconnecting @phone", async ({ library: page }) => {
  await openSettings(page, "RomM");
  await page.getByRole("button", { name: "Disconnect", exact: true }).click();
  await expect(page.getByLabel("Server address")).toHaveValue("https://romm.home.lan");
  await page.getByRole("button", { name: "Disconnect from RomM?" }).click();
  await expect(page.getByText("Disconnected from RomM. Local games and saves are kept.")).toBeVisible();
  const sync = page.getByRole("switch", { name: "Sync saves automatically" });
  await expect(sync).toHaveCount(0);

  await page.reload();
  await openSettings(page, "RomM");
  await expect(page.getByLabel("Server address")).toHaveValue("");
  await expect(page.getByLabel("Username")).toHaveValue("");
  await expect(page.getByRole("button", { name: "Disconnect", exact: true })).toHaveCount(0);
  await page.getByLabel("Server address").fill("https://romm.home.lan");
  await page.getByLabel("Username").fill("pau");
  await page.getByLabel("Password").fill("example");
  await page.getByRole("button", { name: "Connect and verify" }).click();
  await expect(page.getByText(/Connected to romm\.home\.lan/)).toBeVisible();
  await expect(sync).toHaveCount(0);
  await expect(page.getByText(/While signed in, saves also sync automatically/)).toBeVisible();
});



test("order lists: games and BIOS in Library, ports and emulators in Store, covers in Appearance", async ({ library: page }) => {
  await openSettings(page, "Store");
  const ports = page.getByRole("list", { name: "Ports order" });
  await expect(ports.locator("li").first()).toContainText("Quiver");
  await ports.getByRole("button", { name: "Move RecompLauncher up" }).click();
  await expect(ports.locator("li").first()).toContainText("RecompLauncher");
  await openSettingsSection(page, "Library");
  const bios = page.getByRole("list", { name: "BIOS order" });
  await expect(bios.locator("li").first()).toContainText("RomM");
  await bios.getByRole("button", { name: "Move BIOS folder up" }).click();
  await expect(bios.locator("li").first()).toContainText("BIOS folder");
});

test("Store settings offer pre-releases as an opt-in @phone", async ({ library: page }) => {
  await openSettings(page, "Store");
  const pre = page.getByRole("switch", { name: /Offer pre-releases as updates/ });
  await expect(pre).toHaveAttribute("aria-checked", "false");
  await pre.click();
  await expect(pre).toHaveAttribute("aria-checked", "true");
});


test("saves of Android apps sync unless switched off, on phones only @phone", async ({ library: page }, info) => {
  await openSettings(page, "Store");
  const sync = page.getByRole("switch", { name: /Sync saves of Android apps/ });
  if (info.project.name !== "phone") return void (await expect(sync).toHaveCount(0));
  await expect(sync).toHaveAttribute("aria-checked", "true");
  await sync.click();
  await expect(sync).toHaveAttribute("aria-checked", "false");
  await openSettingsSection(page, "Library");
  await openSettingsSection(page, "Store");
  await expect(sync).toHaveAttribute("aria-checked", "false");
});

test("what the old app container left can be cleared, once it is there @phone", async ({ library: page }, info) => {
  await openSettings(page, "Library");
  await expect(page.getByRole("region", { name: "Storage" })).toBeVisible();
  const row = page.locator(".setting-row", { hasText: "Old app container" });
  if (info.project.name !== "phone") return void (await expect(row).toHaveCount(0));
  await expect(row).toContainText("640 MB");
  await row.getByRole("button", { name: "Clear old app container" }).click();
  await row.getByRole("button", { name: "Delete it for good?" }).click();
  await expect(row).toHaveCount(0);
});

test("bug report respects the log switch when previewing and editing @phone", async ({ library: page }) => {
  await openSettings(page, "Report a bug");
  await page.getByRole("textbox", { name: "Title", exact: true }).fill("Saves do not sync");
  await page.getByRole("textbox", { name: "What happened", exact: true }).fill("The save stays on this device.");
  const logs = page.getByRole("switch", { name: /Include Romora's log/ });
  await expect(logs).toHaveAttribute("aria-checked", "true");
  await logs.focus();
  await page.keyboard.press("Space");
  await expect(logs).toHaveAttribute("aria-checked", "false");
  await page.getByRole("button", { name: "Preview report", exact: true }).click();
  const report = page.getByLabel("Report text");
  await expect(report).toContainText("The save stays on this device.");
  await expect(report).not.toContainText("Log (last 3 lines)");
  await page.getByRole("button", { name: "Edit", exact: true }).click();
  await expect(logs).toHaveAttribute("aria-checked", "false");
  await logs.click();
  await page.getByRole("button", { name: "Preview report", exact: true }).click();
  await expect(report).toContainText("Log (last 3 lines)");
});

test("RomM, Achievements and Saves share row spacing and control alignment @phone", async ({ library: page }) => {
  await page.getByRole("button", { name: "Settings", exact: true }).click();
  const measurements = [];
  for (const section of ["RomM", "Achievements", "Saves"]) {
    await openSettingsSection(page, section);
    await expect(page.locator(".setting-row").nth(1)).toBeVisible();
    // Wait for the page's entrance animation before comparing screen positions.
    await page.locator(".settings-page").evaluate(async (element) => {
      await Promise.all(element.getAnimations().map((animation) => animation.finished));
    });
    const rows = await page.locator(".setting-row").evaluateAll((elements) => elements.map((element) => {
      const row = element.getBoundingClientRect();
      const control = element.querySelector(".setting-control")!.getBoundingClientRect();
      return { x: row.x, y: row.y, width: row.width, height: row.height, controlX: control.x, controlHeight: control.height };
    }));
    for (let i = 1; i < rows.length; i++) {
      expect(rows[i].y - rows[i - 1].y - rows[i - 1].height, `${section}: row gap`).toBeCloseTo(6, 0);
      expect(rows[i].height, `${section}: equal row heights`).toBe(rows[0].height);
      expect(rows[i].controlHeight, `${section}: equal control heights`).toBe(rows[0].controlHeight);
    }
    // Introductory text and group headings may move the first row vertically.
    // Compare the shared row dimensions and horizontal control alignment.
    const { y, ...alignment } = rows[0];
    measurements.push(alignment);
  }
  for (const row of measurements.slice(1)) {
    expect(row).toEqual(measurements[0]);
  }
});


test("choices become dropdowns in narrow controls and retain their value on resize @phone", async ({ library: page }) => {
  await openSettings(page, "Appearance");
  await page.setViewportSize({ width: 1280, height: 900 });
  const themeButtons = page.getByRole("radiogroup", { name: "Theme", exact: true });
  await expect(themeButtons).toBeVisible();
  await choose(page, "Theme", "Light");
  // This is still the desktop layout: the control's width, not the phone breakpoint, decides.
  await page.setViewportSize({ width: 760, height: 900 });
  const theme = page.getByRole("combobox", { name: "Theme", exact: true });
  await expect(theme).toBeVisible();
  await expect(theme).toHaveValue("light");
  await expect(themeButtons).toBeHidden();
  await theme.focus();
  await page.keyboard.press("Home");
  await expect(theme).toHaveValue("dark");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  for (const label of ["Button icons", "Artwork shape", "If artwork doesn't fit", "Title", "Console", "Port / Emulator", "Info and delete"]) {
    await expect(page.getByRole("combobox", { name: label, exact: true })).toBeVisible();
    await expect(page.getByRole("radiogroup", { name: label, exact: true })).toBeHidden();
  }
  await choose(page, "Artwork shape", "Square");
  await page.setViewportSize({ width: 1280, height: 900 });
  await expect(page.getByRole("radiogroup", { name: "Artwork shape" }).getByRole("radio", { name: "Square" })).toHaveAttribute("aria-checked", "true");
  await page.setViewportSize({ width: 393, height: 851 });
  await openSettingsSection(page, "Saves");
  const conversion = page.getByRole("combobox", { name: "When a save needs converting" });
  await conversion.selectOption("keep");
  await openSettingsSection(page, "Library");
  await expect(page.getByRole("combobox", { name: "Group games by" })).toBeVisible();
  await page.getByRole("button", { name: "Done", exact: true }).click();
  // The preview backend keeps save settings in memory, like a running native backend.
  await openSettings(page, "Saves");
  await expect(conversion).toHaveValue("keep");
});

test("wallpaper providers have secure settings and a separate source order @phone", async ({ library: page }) => {
  await openSettings(page, "Appearance");
  const order = page.getByRole("list", { name: "Wallpaper sources order" });
  await expect(order.locator("li")).toHaveText([/SteamGridDB/, /IGDB/, /ScreenScraper/]);
  await order.getByRole("button", { name: "Move IGDB up", exact: true }).click();
  await expect(order.locator("li").first()).toContainText("IGDB");
  for (const [source, fields] of [
    ["SteamGridDB", ["API key"]],
    ["IGDB", ["Twitch client ID", "Twitch client secret"]],
    ["ScreenScraper", ["Developer ID", "Developer password", "Username", "Password"]],
  ] as const) {
    await openSettingsSection(page, source);
    for (const field of fields) await expect(page.getByLabel(field, { exact: true })).toHaveAttribute("type", "password");
    await page.getByRole("button", { name: "Check", exact: true }).click();
    await expect(page.getByText(/^Fill in .+ first$/)).toBeVisible();
    for (const field of fields) {
      await page.getByLabel(field, { exact: true }).fill("preview-only-key");
      await page.getByLabel(field, { exact: true }).blur();
    }
    await page.getByRole("button", { name: "Check", exact: true }).click();
    await expect(page.getByText("Connected: wallpaper source is ready", { exact: true })).toBeVisible();
  }
  await page.getByRole("button", { name: "Done", exact: true }).click();
  const wallpaper = page.locator(".home-backdrop .wallpaper").last();
  await expect(wallpaper).toBeVisible();
  expect(decodeURIComponent(await wallpaper.getAttribute("src") ?? "")).toContain("igdb:");
  expect(decodeURIComponent(await wallpaper.getAttribute("src") ?? "")).not.toContain("preview-only-key");
  // Simulate an unusable hero image without a network dependency. The next source wins.
  await page.evaluate(() => {
    const Original = window.Image;
    window.Image = class extends Original {
      set src(value: string) {
        if (decodeURIComponent(value).includes("steamgriddb:")) queueMicrotask(() => this.dispatchEvent(new Event("error")));
        else super.src = value;
      }
      get src() { return super.src; }
    } as typeof Image;
  });
  await openSettings(page, "Addons");
  await page.getByRole("switch", { name: "Use IGDB", exact: true }).click();
  await page.getByRole("button", { name: "Done", exact: true }).click();
  await expect.poll(async () => decodeURIComponent(await wallpaper.getAttribute("src") ?? "")).toContain("screenscraper:");
  await openSettings(page, "Addons");
  await page.getByRole("switch", { name: "Use SteamGridDB", exact: true }).click();
  await page.getByRole("switch", { name: "Use ScreenScraper", exact: true }).click();
  await page.getByRole("button", { name: "Done", exact: true }).click();
  await expect(page.locator(".home-backdrop .wallpaper")).toHaveCount(0);

  await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(0);
});
