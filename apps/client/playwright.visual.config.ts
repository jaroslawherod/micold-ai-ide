// Visual regression config (#2381 M4): Chromium only, pixel baselines in the git-ignored
// e2e/visual-baseline/ (captured from the merge base, never committed). `mise run client-visual`.
// VISUAL_OUT writes the pictures to another folder (scripts/autopilot/ui-capture.sh).
// PW_CHROMIUM_CHANNEL=chrome uses an installed Chrome when the Playwright browsers cannot be downloaded.
import { defineConfig, devices } from "@playwright/test";

const PORT = 8092;
const channel = process.env.PW_CHROMIUM_CHANNEL;

export default defineConfig({
  testDir: "e2e/visual",
  testMatch: /visual\.spec\.ts/,
  snapshotPathTemplate: `${process.env.VISUAL_OUT ?? "e2e/visual-baseline"}/{arg}{ext}`,
  forbidOnly: !!process.env.CI,
  retries: 0,
  workers: 1,
  reporter: process.env.CI ? [["list"], ["html", { open: "never" }]] : "list",
  use: { baseURL: `http://127.0.0.1:${PORT}`, trace: "off" },
  webServer: {
    command: `node e2e/serve.mjs dist-mock ${PORT}`,
    url: `http://127.0.0.1:${PORT}/`,
    reuseExistingServer: !process.env.CI,
  },
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"], ...(channel ? { channel } : {}) } }],
});
