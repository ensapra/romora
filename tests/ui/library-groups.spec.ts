import { test, expect, tab } from "./fixtures";

// How the Library groups games: console folders by default, other groupings from Settings.

test("the Library opens on console folders with games, then ports, then emulators @phone", async ({ library: page }) => {
  await tab(page, "Library").click();
  const folders = page.locator("main .folder");
  await expect(folders.filter({ hasText: "Nintendo 64" })).toBeVisible();
  await expect(page.locator("main .card")).toHaveCount(0);

  await folders.filter({ hasText: "PlayStation" }).click();
  await expect(page.getByRole("heading", { name: "PlayStation", level: 2 })).toBeVisible();
  const titles = page.locator("main h3.section-title");
  await expect(titles.first()).toContainText("Games");
  await expect(titles.last()).toContainText("Emulators");
  await expect(page.getByRole("region", { name: "Emulators" })).toContainText("DuckStation");
  await expect(page.locator("main .card").filter({ hasText: "Crash Bandicoot" })).toBeVisible();
  await expect(page.locator("main .card").filter({ hasText: "Super Metroid" })).toHaveCount(0);

  // Back (or Esc, B on a controller) returns to the folders, on the one just left.
  await page.keyboard.press("Escape");
  await expect(folders.filter({ hasText: "PlayStation" })).toBeFocused();
  await folders.filter({ hasText: "PlayStation" }).click();
  await page.getByRole("button", { name: "Back to consoles" }).click();
  await expect(folders.first()).toBeVisible();
});

test("Settings changes the grouping to alphabetical, split by letter", async ({ library: page }) => {
  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Library", exact: true }).click();
  const group = page.getByRole("radiogroup", { name: "Group games by" });
  await expect(group.getByRole("radio", { name: "Console" })).toHaveAttribute("aria-checked", "true");
  await group.getByRole("radio", { name: "A–Z" }).click();
  await page.getByRole("button", { name: "Done" }).click();

  await tab(page, "Library").click();
  // No jump strip: the sections just scroll.
  await expect(page.getByRole("navigation", { name: "Letters" })).toHaveCount(0);
  await expect(page.getByRole("region", { name: "B", exact: true })).toContainText("Banjo-Kazooie");
  await expect(page.locator("main .folder")).toHaveCount(0);
});
