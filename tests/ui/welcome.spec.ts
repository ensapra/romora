import type { Page } from "@playwright/test";
import { test, expect } from "./fixtures";

// The welcome flow, from an empty install to the library.

test.beforeEach(async ({ page }) => {
  await page.goto("/?plainart");
  await page.evaluate(() => localStorage.clear());
  await page.reload();
});

async function addFolder(page: Page) {
  await page.getByRole("button", { name: "Add source" }).click();
  await page.getByLabel("Source type").selectOption({ label: "Local folder" });
  await page.getByRole("button", { name: "Browse" }).click();
  await page.getByRole("button", { name: "Add source" }).click();
}

test("RomM: add the server, saves synced with RomM @phone", async ({ page }) => {
  await expect(page.getByRole("heading", { name: "Add your game sources" })).toBeVisible();
  const next = page.getByRole("button", { name: "Continue" });
  await expect(next).toBeDisabled();

  await page.getByRole("button", { name: "Add source" }).click();
  await page.getByLabel("Server address").fill("romm.example.com");
  await page.getByLabel("Username").fill("player");
  await expect(page.getByRole("button", { name: "Add source" })).toBeDisabled();
  await page.getByLabel("Password").fill("secret");
  await page.getByRole("button", { name: "Add source" }).click();
  await expect(page.getByRole("list", { name: "Library sources" })).toContainText("romm.example.com");
  await next.click();

  await expect(page.getByRole("heading", { name: "Where should saves go?" })).toBeVisible();
  await expect(page.getByRole("button", { name: /Sync with RomM/ })).toHaveAttribute("aria-pressed", "true");
  await page.getByRole("button", { name: "Continue" }).click();

  await expect(page.getByRole("heading", { name: "Where are your BIOS files?" })).toBeVisible();
  await expect(page.getByRole("button", { name: /From RomM/ })).toContainText("Uses your RomM server's firmware.");
  await page.getByRole("button", { name: "Continue" }).click();

  await expect(page.getByRole("heading", { name: "Ports and emulators" })).toBeVisible();
  await page.getByRole("button", { name: "Finish" }).click();

  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
});

test("Back returns to the sources and keeps them", async ({ page }) => {
  await addFolder(page);
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByRole("heading", { name: "Where should saves go?" })).toBeVisible();
  await page.getByRole("button", { name: "Back" }).click();
  await expect(page.getByRole("heading", { name: "Add your game sources" })).toBeVisible();
  await expect(page.getByRole("list", { name: "Library sources" })).toContainText("ROMs");
});

test("Folder: saves synced with a separate RomM sign-in", async ({ page }) => {
  await addFolder(page);
  await expect(page.getByRole("list", { name: "Library sources" })).toContainText("ROMs");
  await page.getByRole("button", { name: "Continue" }).click();

  await page.getByRole("button", { name: /Sync with RomM/ }).click();
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByRole("heading", { name: "Connect to RomM for saves" })).toBeVisible();
  await expect(page.getByText("Step 2 of 4 · Saves")).toBeVisible();
  await page.getByPlaceholder(/romm.example.com/).fill("192.168.1.20:8080");
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByPlaceholder("Username").fill("player");
  await page.getByPlaceholder("Password").fill("secret");
  await page.getByRole("button", { name: "Sign in" }).click();

  await expect(page.getByRole("heading", { name: "Where are your BIOS files?" })).toBeVisible();
  await expect(page.getByRole("button", { name: /From RomM/ })).toContainText("Uses your RomM server's firmware.");
  await page.getByRole("button", { name: "Continue" }).click();

  await expect(page.getByRole("heading", { name: "Ports and emulators" })).toBeVisible();
  await page.getByRole("button", { name: "Finish" }).click();
  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
});

test("Folder: saves only on this device skip the RomM sign-in", async ({ page }) => {
  await addFolder(page);
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByRole("button", { name: /Only on this device/ }).click();
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByRole("heading", { name: "Where are your BIOS files?" })).toBeVisible();
  await page.getByRole("button", { name: /Only this folder/ }).click();
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByRole("heading", { name: "Ports and emulators" })).toBeVisible();
});
