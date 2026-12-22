import { test, expect } from "./fixtures";

// The welcome flow, from an empty install to the library.

test.beforeEach(async ({ page }) => {
  await page.goto("/?plainart");
  await page.evaluate(() => localStorage.clear());
  await page.reload();
});

test("RomM: address, sign-in, then folders @phone", async ({ page }) => {
  await expect(page.getByRole("heading", { name: "Do you use RomM?" })).toBeVisible();
  await expect(page.getByRole("button", { name: /Yes, use RomM/ })).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Continue" }).click();

  await page.getByPlaceholder(/romm.example.com/).fill("romm.example.com");
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByPlaceholder("Username").fill("player");
  await page.getByPlaceholder("Password").fill("secret");
  await page.getByRole("button", { name: "Sign in" }).click();

  await expect(page.getByRole("heading", { name: "Where should your files go?" })).toBeVisible();
  await expect(page.getByText(/Step 2 of \d · Folders/)).toBeVisible();
  await page.getByRole("button", { name: "Finish" }).click();
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
});

test("No RomM: straight to folders, Back returns to the choice", async ({ page }) => {
  await page.getByRole("button", { name: /No, only this device/ }).click();
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByRole("heading", { name: "Where should your files go?" })).toBeVisible();
  for (const name of ["Games", "Saves", "BIOS", "Ports and emulators"]) await expect(page.locator(".panel")).toContainText(name);
  await page.getByRole("button", { name: "Back" }).click();
  await expect(page.getByRole("button", { name: /No, only this device/ })).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByRole("button", { name: "Finish" }).click();
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
});
