// #2989 (row L26): the coordinator desk in a real browser against the local stack's web client, orchestrator
// and coordinator pods. It signs in with the one-time link, creates two coordinators in the page, sees the first
// one run with a composer, that a reload keeps the selected one, that "All sessions" has a way back to it, and
// removes both in the page. A runner has room for one coordinator pod, so the second may wait for its place: of
// that one only the selection and a state in words are asked for.
// Usage: MICOLD_DESK_URL=<sign-in link> node e2e-desk-browser.mjs <timeout s>
// The link is a credential: it comes in the environment and no message prints it.
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const client = fileURLToPath(new URL("../../apps/client/package.json", import.meta.url));
const { chromium, expect } = createRequire(client)("@playwright/test");
const link = process.env.MICOLD_DESK_URL;
const timeout = Number(process.argv[2] ?? 240) * 1000;
const say = (msg) => console.log(`e2e-desk-browser: ${msg}`);
const clean = (text) => String(text).replaceAll(/link=[^\s"'&]+/g, "link=***");
if (!link) {
  console.error("e2e-desk-browser: MICOLD_DESK_URL is not set");
  process.exit(1);
}

const NAMES = ["desk-one", "desk-two"];
const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, locale: "en-US" });
page.setDefaultTimeout(30_000);
const id = (testID) => page.getByTestId(testID);
const see = (locator, ms = 30_000) => expect(locator).toBeVisible({ timeout: ms });
const selected = (name) => expect(id("desk-header")).toContainText(name, { timeout: 30_000 });

async function create(name) {
  await id("new-coordinator-action").click();
  const dialog = id("new-coordinator-dialog");
  await dialog.getByRole("textbox").first().fill(name);
  await dialog.getByRole("checkbox").first().click();
  await dialog.getByTestId("new-coordinator-submit").click();
  await selected(name);
  await see(id(`coordinator-row-${name}`));
}

async function remove(name) {
  await id(`coordinator-row-${name}`).click();
  await selected(name);
  await id("desk-menu").click();
  await id("coordinator-remove").click();
  await id("coordinator-remove-dialog-confirm").click();
  await expect(id(`coordinator-row-${name}`)).toHaveCount(0, { timeout: 120_000 });
}

try {
  await page.goto(link);
  await see(id("desk"), 60_000);
  say("signed in; the app opens on the desk");
  await create(NAMES[0]);
  await expect(id("coordinator-state")).toHaveText("running", { timeout });
  await expect(page.getByLabel("Prompt", { exact: true })).toBeEditable({ timeout: 60_000 });
  say("the first coordinator runs and takes a goal");
  await create(NAMES[1]);
  await expect(id("coordinator-state")).toHaveText(/^(starting|running)$/);
  await page.reload();
  await selected(NAMES[1]);
  say("a reload keeps the second one selected");
  await id("all-sessions-entry").click();
  await see(id("overview-pane"));
  await id("coordinators-destination").click();
  await selected(NAMES[1]);
  say("All sessions leads back to it");
  for (const name of NAMES) await remove(name);
  say("both are removed");
} catch (err) {
  console.error(`e2e-desk-browser: ${clean(err?.message ?? err)}`);
  console.error(`e2e-desk-browser: at ${clean(page.url())}`);
  process.exitCode = 1;
} finally {
  await browser.close();
}
