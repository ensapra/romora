import { defineConfig, devices } from "@playwright/test";

// UI tests: the real Svelte UI in a browser, backed by the preview's mock backend (src/lib/api/mock.ts),
// so every screen and flow can be driven without Tauri, a RomM server or a controller.
// Run with `npm run test:ui`; `npm run test:ui -- --headed` to watch.
export default defineConfig({
  testDir: "tests/ui",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  // CI runners have 4 cores; Playwright's default uses half of them.
  workers: process.env.CI ? 4 : undefined,
  reporter: process.env.CI ? [["github"], ["html", { open: "never" }]] : "list",
  use: {
    baseURL: "http://localhost:4173",
    launchOptions: { executablePath: process.env.ROMORA_TEST_CHROMIUM },
    // Recording a trace for every test costs a lot of CPU; a failing test is retried once with one.
    trace: "on-first-retry",
    screenshot: "only-on-failure",
  },
  projects: [
    { name: "desktop", use: { ...devices["Desktop Chrome"], viewport: { width: 1280, height: 800 } } },
    { name: "phone", use: { ...devices["Pixel 7"] }, grep: /@phone/ },
  ],
  webServer: {
    command: "npx vite --config preview/vite.config.ts --port 4173 --strictPort",
    url: "http://localhost:4173",
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
  },
});
