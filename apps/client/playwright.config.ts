// Playwright for the web client (#1735, FR-018, T055): the mock web export (`pnpm web:export:mock`)
// served statically, in Chromium, Firefox and WebKit. The screenshot spec runs in Chromium only, the
// reference browser of the visual pass (FR-021). Locally, PW_CHROMIUM_CHANNEL=chrome uses an
// installed Chrome when the Playwright browsers cannot be downloaded.
import { defineConfig, devices } from "@playwright/test";

const PORT = 8091;
const channel = process.env.PW_CHROMIUM_CHANNEL;

export default defineConfig({
  testDir: "e2e",
  // The pixel spec has its own config and baselines (playwright.visual.config.ts, #2381 M4); a project
  // testIgnore replaces this one, so each project lists `visual` itself.
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  // #3372: Playwright's default is half the logical cores, 2 on the 4 vCPU runner, which left the jobs
  // minutes short of their 30 minute limit.
  workers: process.env.CI ? 3 : undefined,
  reporter: process.env.CI ? [["list"], ["html", { open: "never" }]] : "list",
  // #3286: in CI only a retry is traced. Recording every test, to discard the trace when it passes,
  // cost WebKit about a third of its run and took the job past its time limit.
  use: { baseURL: `http://127.0.0.1:${PORT}`, trace: process.env.CI ? "on-first-retry" : "retain-on-failure" },
  webServer: {
    command: `node e2e/serve.mjs dist-mock ${PORT}`,
    url: `http://127.0.0.1:${PORT}/`,
    reuseExistingServer: !process.env.CI,
  },
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"], ...(channel ? { channel } : {}) }, testIgnore: [/e2e\/visual\//] },
    { name: "firefox", use: { ...devices["Desktop Firefox"] }, testIgnore: [/screenshots\.spec/, /e2e\/visual\//] },
    { name: "webkit", use: { ...devices["Desktop Safari"] }, testIgnore: [/screenshots\.spec/, /e2e\/visual\//] },
  ],
});
