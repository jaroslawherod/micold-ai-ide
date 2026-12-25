// M0 audit capture (#2381): screenshots of every reachable screen and state of apps/client against the
// mock build (`pnpm --filter @micold/client web:export:mock`), wide (1280) and narrow (390), light and dark.
// Usage, from the repo root:  node specs/2381-ui-design-rules/audit/capture.mjs
// It serves apps/client/dist-mock itself and writes PNGs next to this file.
import { createRequire } from "node:module";
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const outDir = process.env.OUT_DIR ? resolve(process.env.OUT_DIR) : here; // ui-capture.sh points it outside the worktree
const client = resolve(here, "..", "..", "..", "apps", "client");
const pw = createRequire(client + "/package.json")("@playwright/test");
// PW_BROWSER=firefox when Chromium cannot start (missing system libraries); the reference is Chromium.
const chromium = pw[process.env.PW_BROWSER ?? "chromium"];
const PORT = 8093;
const server = spawn("node", ["e2e/serve.mjs", "dist-mock", String(PORT)], { cwd: client, stdio: "ignore" });
await new Promise((r) => setTimeout(r, 1500));
const base = `http://127.0.0.1:${PORT}`;
const browser = await chromium.launch({ channel: process.env.PW_CHROMIUM_CHANNEL });
const failures = [];
const mock = (page, fn, ...args) => page.evaluate(([f, a]) => globalThis.__micoldMock[f](...a), [fn, args]);
const tid = (page, id) => page.getByTestId(id);
const signIn = async (page, query = "") => {
  await page.goto(`${base}/${query}`);
  await page.getByRole("button", { name: /GitHub/ }).click();
  await tid(page, "overview-pane").waitFor();
};
const openNav = async (page, narrow) => {
  if (narrow) await tid(page, "nav-toggle").click();
};
const openFirstSession = async (page, narrow) => {
  if (narrow) await tid(page, "nav-toggle").click();
  await tid(page, "session-row").first().click();
  await tid(page, "session-title").waitFor();
};

// Each screen: name, extra query (null = not signed in), steps. `narrow` tells a step the drawer is modal.
const screens = [
  ["sign-in", null, async (page) => { await page.goto(base + "/"); await page.getByRole("button", { name: /GitHub/ }).waitFor(); }],
  ["overview", "", async () => {}],
  ["overview-no-daemon", "?mock-daemons=offline", async () => {}],
  ["drawer-open", "", async (page, narrow) => { await openNav(page, narrow); }],
  ["session-transcript", "", async (page, narrow) => { await mock(page, "seedToolRun", "d1-p1-l1-s1"); await openFirstSession(page, narrow); }],
  ["session-tool-edge-cases", "", async (page, narrow) => { await mock(page, "seedToolEdgeCases", "d1-p1-l1-s1"); await openFirstSession(page, narrow); }],
  ["session-long-transcript", "", async (page, narrow) => { await mock(page, "seedLongTranscript", "d1-p1-l1-s1"); await openFirstSession(page, narrow); }],
  ["session-offline-banner", "", async (page, narrow) => { await openFirstSession(page, narrow); await mock(page, "dropConnection"); await page.waitForTimeout(600); }],
  ["session-menu", "", async (page, narrow) => { await openFirstSession(page, narrow); await tid(page, "session-menu").click(); }],
  ["composer-menu", "", async (page, narrow) => { await openFirstSession(page, narrow); await tid(page, "composer-menu").click(); }],
  ["changes-worktree", "", async (page, narrow) => {
    await openNav(page, narrow);
    await tid(page, "sidebar-tree").getByRole("button", { name: "Show changes of feature-2" }).first().click();
    await tid(page, "changes-view").waitFor();
    await tid(page, "changed-file").filter({ hasText: "src/app.ts" }).click();
  }],
  ["changes-root", "", async (page, narrow) => {
    await openNav(page, narrow);
    await tid(page, "sidebar-tree").getByRole("button", { name: "Show changes of default worktree" }).first().click();
    await tid(page, "changes-view").waitFor();
  }],
  ["new-session-dialog", "", async (page) => { await page.getByRole("button", { name: "New session", exact: true }).first().click(); await tid(page, "new-session-dialog").waitFor(); }],
  ["add-project-dialog", "", async (page, narrow) => { await openNav(page, narrow); await tid(page, "add-project-action").click(); await tid(page, "add-project-dialog").waitFor(); }],
  ["new-worktree-dialog", "", async (page, narrow) => { await openNav(page, narrow); await tid(page, "new-worktree-action").first().click(); await tid(page, "new-worktree-dialog").waitFor(); }],
  ["project-setup-dialog", "", async (page, narrow) => { await openNav(page, narrow); await tid(page, "project-actions").first().click(); await tid(page, "project-setup-action").click(); await tid(page, "project-setup-dialog").waitFor(); }],
  ["forget-project-dialog", "", async (page, narrow) => { await openNav(page, narrow); await tid(page, "project-actions").first().click(); await tid(page, "forget-project-action").click(); await tid(page, "forget-project-dialog").waitFor(); }],
  ...["account", "appearance", "projects", "daemons", "integrations", "tokens"].map((s) => [
    `settings-${s}`, "",
    async (page) => { await tid(page, "settings-open").click(); await tid(page, "settings-page").waitFor(); await tid(page, `settings-section-${s}`).click(); await tid(page, `settings-body-${s}`).waitFor(); },
  ]),
  ["quick-switcher", "", async (page) => { await page.keyboard.press("Control+k"); await page.waitForTimeout(400); }],
];

for (const scheme of ["light", "dark"]) {
  for (const [wname, width, height] of [["wide", 1280, 800], ["narrow", 390, 800]]) {
    for (const [name, query, steps] of screens) {
      if (process.env.SKIP_EXISTING && existsSync(resolve(outDir, `${name}.${wname}.${scheme}.png`))) continue; // resume an interrupted run
      const ctx = await browser.newContext({ viewport: { width, height }, colorScheme: scheme, reducedMotion: "reduce" });
      const page = await ctx.newPage();
      const file = resolve(outDir, `${name}.${wname}.${scheme}.png`);
      try {
        if (query !== null) await signIn(page, query);
        await steps(page, width < 600);
        await page.waitForTimeout(250);
        await page.screenshot({ path: file });
      } catch (e) {
        failures.push(`${name}.${wname}.${scheme}: ${String(e.message).split("\n")[0]}`);
      }
      await ctx.close();
    }
  }
}
await browser.close();
server.kill();
console.log(failures.length ? "FAILED:\n" + failures.join("\n") : "all captured");
