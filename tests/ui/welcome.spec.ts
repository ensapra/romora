import { test, expect } from "./fixtures";

// The welcome flow, from an empty install to the library.

test.beforeEach(async ({ page }) => {
  await page.goto("/?plainart");
  await page.evaluate(() => localStorage.clear());
  await page.reload();
});

test("RomM: address, sign-in, folders, saves synced with RomM @phone", async ({ page }) => {
  await expect(page.getByRole("heading", { name: "Where are your games?" })).toBeVisible();
  await page.getByRole("button", { name: /RomM server/ }).click();

  await expect(page.getByRole("heading", { name: "Connect to RomM" })).toBeVisible();
  const address = page.getByPlaceholder(/romm.example.com/);
  await address.fill("not a server");
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByText("Could not reach that address")).toBeVisible();

  await address.fill("romm.example.com");
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByText(/Found RomM 5\.4\.1 at/)).toBeVisible();

  const signIn = page.getByRole("button", { name: "Sign in" });
  await page.getByPlaceholder("Username").fill("player");
  await expect(signIn).toBeDisabled();
  await page.getByPlaceholder("Password").fill("secret");
  await signIn.click();

  await expect(page.getByRole("heading", { name: "Where should downloads go?" })).toBeVisible();
  await page.getByRole("button", { name: "Continue" }).click();

  await expect(page.getByRole("heading", { name: "Where should saves go?" })).toBeVisible();
  await expect(page.getByRole("button", { name: /Sync with RomM/ })).toHaveAttribute("aria-pressed", "true");
  await expect(page.getByText("Uses the RomM server you just signed in to.", { exact: false })).toBeVisible();
  await page.getByRole("button", { name: "Continue" }).click();

  await expect(page.getByRole("heading", { name: "Where are your BIOS files?" })).toBeVisible();
  await expect(page.getByRole("button", { name: /From RomM/ })).toContainText("Uses your RomM server's firmware.");
  await page.getByRole("button", { name: "Continue" }).click();

  await expect(page.getByRole("heading", { name: "Ports and emulators" })).toBeVisible();
  await page.getByRole("button", { name: "Finish" }).click();

  await expect(page.getByRole("navigation", { name: "Sections" })).toBeVisible();
});

test("Back returns to the previous step and keeps what was typed", async ({ page }) => {
  await page.getByRole("button", { name: /RomM server/ }).click();
  await page.getByPlaceholder(/romm.example.com/).fill("romm.example.com");
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  await page.getByRole("button", { name: "Back" }).click();
  await expect(page.getByPlaceholder(/romm.example.com/)).toHaveValue("romm.example.com");
  await page.getByRole("button", { name: "Back" }).click();
  await expect(page.getByRole("heading", { name: "Where are your games?" })).toBeVisible();
});

test("Folder: scan, then saves synced with a separate RomM sign-in", async ({ page }) => {
  await page.getByRole("button", { name: /Folder on this device/ }).click();
  await page.getByRole("button", { name: "Choose folder" }).click();
  await expect(page.getByText(/Found 12 games on 5 consoles/)).toBeVisible();
  await page.getByRole("button", { name: "Continue" }).click();

  await expect(page.getByText("Sign in to a RomM server next.", { exact: false })).toBeVisible();
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByRole("heading", { name: "Connect to RomM for saves" })).toBeVisible();
  await expect(page.getByText("Step 2 of 4 · Saves")).toBeVisible();
  await page.getByPlaceholder(/romm.example.com/).fill("192.168.1.20:8080");
  // The mock only accepts addresses with a dot or localhost, like a real probe would fail on garbage.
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
  await page.getByRole("button", { name: /Folder on this device/ }).click();
  await page.getByRole("button", { name: "Choose folder" }).click();
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByRole("button", { name: /Only on this device/ }).click();
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByRole("heading", { name: "Where are your BIOS files?" })).toBeVisible();
  await page.getByRole("button", { name: /Only this folder/ }).click();
  await page.getByRole("button", { name: "Continue" }).click();
  await expect(page.getByRole("heading", { name: "Ports and emulators" })).toBeVisible();
});
