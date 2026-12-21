import { test, expect, tab } from "./fixtures";

test("mixed cover shapes share a height and the height slider persists @phone", async ({ page }) => {
  // Keep the images deterministic while exercising the real image-loading and sizing path.
  await page.route("https://raw.githubusercontent.com/libretro-thumbnails/**", (route) => {
    const url = route.request().url();
    const width = url.includes("Super_Nintendo") || url.includes("Nintendo_64") ? 450
      : url.includes("Genesis") ? 200 : 300;
    return route.fulfill({ contentType: "image/svg+xml", body:
      `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="300"><rect width="100%" height="100%" fill="teal"/></svg>` });
  });
  await page.addInitScript(() => {
    if (!localStorage.getItem("romora-prefs"))
      localStorage.setItem("romora-prefs", JSON.stringify({ libraryGroup: "type", coverSize: 8, perRow: 2 }));
  });
  await page.goto("/?demo");
  await tab(page, "Library").click();
  const covers = page.locator("main .card .art");
  const first = covers.first();
  await expect(first.locator("img")).toBeVisible();
  const expected = Math.min(216, ((page.viewportSize()?.width ?? 1280) - 64) / 1.6);
  await expect.poll(async () => (await first.boundingBox())?.height).toBeCloseTo(expected, 1);

  // A square, a landscape cover and a portrait cover keep their full image at the same height.
  for (const [name, ratio] of [["Pokémon Emerald", 1], ["Super Metroid", 1.5], ["Sonic the Hedgehog 2", 2 / 3]] as const) {
    const art = covers.and(page.getByRole("button", { name: new RegExp(name) }));
    await art.scrollIntoViewIfNeeded();
    await expect.poll(async () => {
      const box = await art.boundingBox();
      return box ? box.width / box.height : 0;
    }).toBeCloseTo(ratio, 2);
    await expect.poll(async () => (await art.locator("img").boundingBox())?.height).toBeCloseTo(expected, 1);
  }
  await expect.poll(() => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);

  await page.getByRole("button", { name: "Settings", exact: true }).click();
  await page.getByRole("navigation", { name: "Settings sections" }).getByRole("button", { name: "Appearance", exact: true }).click();
  const slider = page.getByRole("slider", { name: "Cover height" });
  await expect(slider).toHaveValue("8");
  await expect(page.getByRole("slider", { name: "Games per row" })).toHaveCount(0);
  await slider.focus();
  await slider.press("Home");
  for (let i = 0; i < 3; i++) await slider.press("ArrowRight");
  await expect(slider).toHaveValue("4");
  await page.getByRole("button", { name: "Done", exact: true }).click();
  await expect.poll(async () => (await first.boundingBox())?.height).toBeCloseTo(120, 1);

  await page.reload();
  await tab(page, "Library").click();
  await expect.poll(async () => (await first.boundingBox())?.height).toBeCloseTo(120, 1);
});
