// Renders every board of direction-{a,b,c}.html to PNG: mockups/png/<direction>/<board>.<theme>.png,
// plus a full sheet per direction and the side-by-side index. Needs a Chromium that can start:
//   node specs/2381-ui-design-rules/mockups/build.mjs && node specs/2381-ui-design-rules/mockups/render.mjs
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const client = resolve(here, "..", "..", "..", "apps", "client");
const pw = createRequire(client + "/package.json")("@playwright/test");
const browser = await pw[process.env.PW_BROWSER ?? "chromium"].launch({ channel: process.env.PW_CHROMIUM_CHANNEL });
const boards = ["shell", "transcript", "composer", "changes", "settings", "dialog", "empty", "error"];
for (const d of ["a", "b", "c"]) {
  mkdirSync(resolve(here, "png", d), { recursive: true });
  const page = await browser.newPage({ viewport: { width: 1700, height: 1000 } });
  await page.goto("file://" + resolve(here, `direction-${d}.html`));
  for (const theme of ["light", "dark"]) {
    for (const b of boards) await page.locator(`#${b}-${theme}`).screenshot({ path: resolve(here, "png", d, `${b}.${theme}.png`) });
  }
  await page.screenshot({ path: resolve(here, "png", d, "sheet.png"), fullPage: true });
  await page.close();
}
const page = await browser.newPage({ viewport: { width: 2100, height: 1000 } });
await page.goto("file://" + resolve(here, "index.html"));
await page.waitForTimeout(500);
await page.screenshot({ path: resolve(here, "png", "index.png") });
await browser.close();
console.log("rendered");
