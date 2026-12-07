import { test, expect } from "./fixtures";
import type { Page } from "@playwright/test";

// Settings screen: sections, appearance, storage folders, GitHub sign-in, switching library.

async function openSettings(page: Page, section: string) {
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: section, exact: true }).click();
  await expect(page.locator(".settings h2").last()).toHaveText(section);
}

test("theme and grid settings apply at once and survive a restart @phone", async ({ library: page }) => {
  await openSettings(page, "Appearance");
  await page.getByRole("radiogroup", { name: "Theme" }).getByRole("radio", { name: "Light" }).click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  const hideTitle = page.getByRole("radiogroup", { name: "Title", exact: true }).getByRole("radio", { name: "No", exact: true });
  await hideTitle.click();
  await expect(hideTitle).toHaveAttribute("aria-checked", "true");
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
  await title.getByRole("radio", { name: "On Hover" }).click();
  const consoleSetting = page.getByRole("radiogroup", { name: "Console" });
  await consoleSetting.getByRole("radio", { name: "No" }).click();
  const tag = page.getByRole("radiogroup", { name: "Port / Emulator" });
  await tag.getByRole("radio", { name: "Always" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  await page.reload();
  await openSettings(page, "Appearance");
  await expect(shape.getByRole("radio", { name: "Square" })).toHaveAttribute("aria-checked", "true");
  await expect(title.getByRole("radio", { name: "On Hover" })).toHaveAttribute("aria-checked", "true");
  await expect(consoleSetting.getByRole("radio", { name: "No" })).toHaveAttribute("aria-checked", "true");
  await expect(tag.getByRole("radio", { name: "Always" })).toHaveAttribute("aria-checked", "true");
});

test("button icons setting", async ({ library: page }) => {
  await openSettings(page, "Controller");
  const layouts = page.getByRole("radiogroup", { name: "Button icons" });
  await expect(layouts.getByRole("radio", { name: "Auto" })).toHaveAttribute("aria-checked", "true");
  await layouts.getByRole("radio", { name: "PlayStation" }).click();
  await expect(layouts.getByRole("radio", { name: "PlayStation" })).toHaveAttribute("aria-checked", "true");
});

test("game window setting, on computers only @phone", async ({ library: page }, info) => {
  await openSettings(page, "Library");
  const modes = page.getByRole("radiogroup", { name: "Game window" });
  if (info.project.name === "phone") {
    // Android hands games to other apps, which decide for themselves.
    await expect(modes).toHaveCount(0);
    return;
  }
  await expect(modes.getByRole("radio", { name: "Fullscreen" })).toHaveAttribute("aria-checked", "true");
  await modes.getByRole("radio", { name: "Windowed" }).click();
  await expect(modes.getByRole("radio", { name: "Windowed" })).toHaveAttribute("aria-checked", "true");
  await expect(page.getByText("Games open in a normal window.")).toBeVisible();
});

test("moving the games folder asks first, shows progress and lists files kept back", async ({ library: page }) => {
  await openSettings(page, "Library");
  const games = page.locator(".folder").filter({ hasText: "Games" }).first();
  await games.getByRole("button", { name: "Change" }).click();
  await expect(games.getByText("Nothing already in the new folder is replaced or deleted.", { exact: false })).toBeVisible();
  await games.getByRole("button", { name: "Move files" }).click();
  await expect(games.getByRole("progressbar")).toBeVisible();
  await expect(games.getByText(/stayed in the old folder/)).toBeVisible({ timeout: 5_000 });
  await expect(games).toContainText("D:\\Games\\ROMs");
  await expect(games.getByRole("button", { name: "Default" })).toBeVisible();
});

test("GitHub sign-in shows the device code, then the account, and signs out", async ({ library: page }) => {
  await openSettings(page, "GitHub");
  await page.getByRole("button", { name: "Sign in with GitHub" }).click();
  await expect(page.getByText("R0M0-RA42")).toBeVisible();
  await expect(page.getByText("preview-player")).toBeVisible({ timeout: 15_000 });
  await page.getByRole("button", { name: "Sign out of GitHub" }).click();
  await expect(page.getByRole("button", { name: "Sign in with GitHub" })).toBeVisible();
});

test("About shows the version and Updates can't check in the preview", async ({ library: page }) => {
  await openSettings(page, "About");
  await expect(page.locator(".settings")).toContainText("preview");
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Updates" }).click();
  await expect(page.getByRole("button", { name: "Check for updates" })).toBeDisabled();
});

test("removing the last source returns to the welcome screen", async ({ library: page }) => {
  await openSettings(page, "Library");
  await expect(page.getByText("romm.example.com").first()).toBeVisible();
  await page.getByRole("list", { name: "Library sources" }).getByRole("button", { name: /^Remove / }).first().click();
  await expect(page.getByRole("heading", { name: "Add your game sources" })).toBeVisible();
});

test("artwork sources can be reordered @phone", async ({ library: page }) => {
  await openSettings(page, "Artwork");
  const order = page.getByRole("list", { name: "Artwork preference order" });
  await expect(order.getByRole("listitem").first()).toContainText("Beside the game file");
  await page.getByRole("button", { name: "Move RomM up" }).click();
  await expect(order.getByRole("listitem").first()).toContainText("RomM");
});

test("artwork cache can be cleared from the Artwork settings", async ({ library: page }) => {
  await openSettings(page, "Artwork");
  await page.getByRole("button", { name: "Clear artwork cache" }).click();
  await expect(page.getByRole("status").filter({ hasText: "Cleared 4.2 MB" })).toBeVisible();
});

test("on a phone, Settings opens on the section list and each section has a way back @phone", async ({ library: page }) => {
  test.skip((page.viewportSize()?.width ?? 1280) > 600, "phone layout only");
  await page.getByRole("button", { name: "Settings" }).click();
  const sections = page.getByRole("navigation", { name: "Settings sections" });
  await expect(sections.getByRole("group", { name: "Working" })).toBeVisible();
  await sections.getByRole("button", { name: "Library", exact: true }).click();
  await expect(sections).toBeHidden();
  await expect(page.locator(".settings h2").last()).toHaveText("Library");
  const group = page.getByRole("radiogroup", { name: "Group games by" });
  await expect(group.getByRole("radio").first()).toHaveText("Console");
  await expect(group.getByRole("radio").last()).toHaveText("None");
  await page.getByRole("button", { name: "All settings" }).click();
  await expect(sections).toBeVisible();
  await sections.getByRole("button", { name: "Done" }).click();
  await expect(page.locator(".settings")).toHaveCount(0);
});

test("Addons: one list for sources, covers, ports and emulators, each with its own settings @phone", async ({ library: page }) => {
  await openSettings(page, "Addons");
  for (const name of ["RomM · Home server", "Folder · Games", "libretro thumbnails", "Quiver", "RecompLauncher"]) {
    await expect(page.getByText(name, { exact: true }).first()).toBeVisible();
  }
  await expect(page.getByText("Refresh failed, using its last list")).toBeVisible();
  // Opening one shows only what it gives, each on its own switch; saves go to one place.
  await page.getByRole("button", { name: "Open Folder · Games" }).click();
  await expect(page.getByRole("switch", { name: "Ports" })).toHaveCount(0);
  const saves = page.getByRole("switch", { name: /^Saves/ });
  await expect(saves).toHaveAttribute("aria-checked", "false");
  await saves.click();
  await expect(saves).toHaveAttribute("aria-checked", "true");
  await page.getByRole("button", { name: "‹ Addons" }).click();
  await page.getByRole("button", { name: "Open RomM · Home server" }).click();
  await expect(page.getByRole("switch", { name: /^Saves/ })).toHaveAttribute("aria-checked", "false");
  await expect(page.getByLabel("Server address")).toHaveValue("https://romm.home.lan");
  await page.getByRole("button", { name: "‹ Addons" }).click();
  // Updates are automatic; going back undoes the last one.
  await expect(page.getByRole("button", { name: /Update to/ })).toHaveCount(0);
  await page.getByRole("button", { name: "Open Quiver" }).click();
  await page.getByRole("button", { name: "Back to 1.0.0" }).click();
  await expect(page.getByRole("button", { name: "Back to 1.0.0" })).toHaveCount(0);
  // Removing: the first tap arms it, the second removes.
  await page.getByRole("button", { name: "Remove Quiver" }).click();
  await page.getByRole("button", { name: "Remove?" }).click();
  await expect(page.getByRole("switch", { name: "Use Quiver" })).toHaveCount(0);
  // The repository's Addons show without asking; one with a sign-in opens on it.
  const more = page.locator("section", { has: page.getByRole("heading", { name: "More Addons" }) });
  await expect(more.getByText("Needs Romora 0.3.0 or newer")).toBeVisible();
  await more.locator(".addon", { hasText: "Google Drive" }).getByRole("button", { name: "Add" }).click();
  await page.getByRole("button", { name: "Sign in", exact: true }).click();
  await expect(page.getByText("Signed in as pau@example.com")).toBeVisible();
  await page.getByRole("button", { name: "‹ Addons" }).click();
  // The green + adds a RomM server, a folder or an Addon by address.
  await page.getByRole("button", { name: "Add", exact: true }).first().click();
  await page.getByRole("button", { name: "RomM server" }).click();
  await expect(page.getByLabel("Server address")).toHaveValue("");
  await page.getByRole("button", { name: "‹ Addons" }).click();
  await page.locator(".title-add").click();
  await page.getByRole("button", { name: "Addon by address" }).click();
  await page.getByLabel("Addon address").fill("someone/romora-homebrew");
  await page.getByRole("button", { name: "Check", exact: true }).click();
  const preview = page.locator(".addon", { hasText: "Reads example.org" });
  await preview.getByRole("button", { name: "Add", exact: true }).click();
  await expect(page.getByText("romora-homebrew", { exact: true })).toBeVisible();
});

test("Store settings offer pre-releases as an opt-in @phone", async ({ library: page }) => {
  await openSettings(page, "Store");
  const pre = page.getByRole("switch", { name: /Offer pre-releases as updates/ });
  await expect(pre).toHaveAttribute("aria-checked", "false");
  await pre.click();
  await expect(pre).toHaveAttribute("aria-checked", "true");
});
