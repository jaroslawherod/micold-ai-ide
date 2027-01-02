// #2989 (row L26): the coordinator desk in a real browser against the local stack's web client, orchestrator
// and coordinator pods. It signs in with the one-time link, picks the default models in Settings (#2992), creates
// two coordinators in the page, sees the defaults in the first one's header, that a reload keeps the second one
// selected and that "All sessions" has a way back to it, sees each run with a composer that names it, and with the
// status under the list and no strip (#3030), that the right column stays hidden after a reload, what the Workers
// view says, that "All sessions" carries the status in its sidebar and no bar (#3069), that nothing on the desk or in Settings asks for a daemon (#3074), that Settings sends
// no request for a section before its tab is opened (#3109), and removes both in the page. The CI runner's memory holds one local
// coordinator pod at a time (8Gi each), so the second one runs after the first is removed. The defaults are set back
// at the end: the rows after this one share the stack.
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
// The top bar names the selected coordinator (3069).
const selected = (name) => expect(id("coordinator-name")).toHaveText(name, { timeout: 30_000 });
/** Runs `check` with the bar's details panel open, and closes it. */
async function details(check) {
  await id("bar-details").click();
  await see(id("bar-details-panel"));
  await check();
  await page.keyboard.press("Escape");
  await expect(id("bar-details-panel")).toHaveCount(0);
}

/** Runs `check` in the selected coordinator's settings view (#3247), and goes back. */
async function settings(check) {
  await id("desk-menu").click();
  await id("desk-open-settings").click();
  await see(id("coordinator-settings"));
  await check();
  await id("desk-view-back").click();
  await expect(id("coordinator-settings")).toHaveCount(0);
}

/** What a section of Settings asks the orchestrator for (#3109); the page around the sections sends none of it.
 * Not `list_provisioners`: the desk asks it too while no daemon is online. */
const SECTION_READS = [
  "list_github_tokens",
  "list_project_registry",
  "list_upstream_credentials",
  "get_settings",
  "get_label_mapping",
  "get_held_tokens",
  "get_github_tokens",
  "list_interrupted_tasks",
  "list_users",
];
// The names of the requests on the page's sockets, never what is in them.
let sent = [];
page.on("websocket", (socket) =>
  socket.on("framesent", ({ payload }) => {
    const text = String(payload);
    sent.push(...SECTION_READS.filter((name) => text.includes(`"type":"${name}"`)));
  }),
);

/** Settings opens at Account with no request for a section, and Tokens asks for its own when it is opened (#3109 FR-006). */
async function lazySettings() {
  // From before the click, so a read that goes out as the page opens counts; each look waits a while for one to show.
  sent = [];
  await id("settings-open").click();
  await see(id("settings-body-account"));
  await page.waitForTimeout(3_000);
  expect(sent).toEqual([]);
  await id("settings-section-appearance").click();
  await see(id("settings-body-appearance"));
  await page.waitForTimeout(3_000);
  expect(sent).toEqual([]);
  await id("settings-section-tokens").click();
  await see(id("settings-body-tokens"));
  await expect.poll(() => sent, { timeout: 30_000 }).toEqual(expect.arrayContaining(["list_github_tokens", "list_upstream_credentials"]));
  expect(sent.filter((name) => ["get_settings", "get_label_mapping", "list_users"].includes(name))).toEqual([]);
  await id("settings-back").click();
  await see(id("desk"));
}

/** The latest snapshot the page's socket carried, for a failure's report. */
let snapshot;
page.on("websocket", (socket) =>
  socket.on("framereceived", ({ payload }) => {
    const text = String(payload);
    if (!text.includes('"daemons"')) return;
    const message = JSON.parse(text);
    snapshot = message.snapshot ?? message.result?.snapshot ?? (message.daemons ? message : snapshot);
  }),
);

/** What decides the missing-daemon notice, by id and state only: the notices shown, and the daemons, their provisioned rows and the projects' placement, from the snapshot a reload gets. */
async function daemonState() {
  const shown = await page.locator('[data-testid^="no-daemon-"]').evaluateAll((els) => els.map((el) => el.getAttribute("data-testid")));
  snapshot = undefined;
  await page.reload();
  await page.waitForTimeout(5_000);
  return JSON.stringify({
    shown,
    daemons: snapshot?.daemons?.map((d) => ({ id: d.id, status: d.status })),
    provisioned: snapshot?.provisioned?.map((r) => ({ id: r.id, role: r.role, state: r.state, desired: r.desired, lost: r.lost })),
    projects: snapshot?.projects?.map((p) => ({ daemonId: p.daemonId ?? p.daemon_id, coordinator: Boolean(p.coordinator) })),
  });
}

async function create(name) {
  await id("new-coordinator-action").click();
  const dialog = id("new-coordinator-dialog");
  await dialog.getByRole("textbox").first().fill(name);
  await dialog.getByRole("checkbox").first().click();
  await dialog.getByTestId("new-coordinator-submit").click();
  await selected(name);
  await see(id(`coordinator-row-${name}`));
}

/** Picks both default models in Settings, by their names in the menu (#2992 SC-007). */
async function pickDefaults(models) {
  await id("settings-open").click();
  await id("settings-section-coordinators").click();
  for (const [role, name] of Object.entries(models)) {
    await id(`default-model-${role}`).click();
    await id(`default-model-${role}-${name.toLowerCase()}`).click();
    await expect(id(`default-model-${role}`)).toContainText(`: ${name}`, { timeout: 30_000 });
  }
  await id("settings-back").click();
  await see(id("desk"));
}

async function runs(name) {
  // The list says the coordinator's own state; the bar says its run's (FR-023).
  await expect(id(`coordinator-row-${name}`)).toContainText("running", { timeout });
  const field = id("composer-box").getByLabel("Prompt", { exact: true });
  await expect(field).toBeEditable({ timeout: 60_000 });
  await expect(field).toHaveAttribute("placeholder", `Tell ${name} what to do next…`);
  await field.fill("a goal");
  await expect(field).toHaveValue("a goal");
  await field.fill("");
}

/** The one status line under the list (3069), and the panel it opens: connected, a daemon online; no strip. */
async function status() {
  await expect(id("desk-status-connection")).toHaveText("Connected");
  await expect(id("desk-status-daemons")).toHaveText(/^[1-9]\d* of \d+$/, { timeout: 60_000 });
  await id("desk-status-line").click();
  await expect(id("desk-status-panel-daemons")).toHaveText(/^[1-9]\d* of \d+ daemons? online$/);
  await page.keyboard.press("Escape");
  await expect(id("desk-status-panel")).toHaveCount(0);
  await expect(id("status-bar")).toHaveCount(0);
}

/** The right column, hidden from the bar, stays so after a reload, and comes back (3069 FR-202). */
async function hideSide(name) {
  await see(id("desk-side"));
  await id("desk-side-toggle").click();
  await expect(id("desk-side")).toHaveCount(0);
  await page.reload();
  await selected(name);
  await expect(id("desk-side")).toHaveCount(0);
  await id("desk-side-toggle").click();
  await see(id("desk-side"));
}

/** The Workers view (3069 FR-209): this stack starts no worker, so it says that there is none, under its heading. */
async function workers() {
  await id("coordinator-tab-children").click();
  await see(id("coordinator-children"));
  // Like the board, it starts without the right column.
  await expect(id("desk-side")).toHaveCount(0);
  await expect(id("coordinator-children").getByRole("heading", { name: "Workers", exact: true })).toBeVisible();
  // A coordinator that did start one shows it in the table, named by its task or project.
  await see(id("children-empty").or(page.getByRole("table", { name: "Workers" })));
  await id("coordinator-tab-chat").click();
}

/** The daemons are the orchestrator's (#3074): with one linked nothing says that one is missing, Settings has no
 * section for them, and the address the section had opens Settings at its first one. */
async function noDaemons(name) {
  await expect(page.locator('[data-testid^="no-daemon-"]')).toHaveCount(0);
  // Read on a pass too: which daemons the page had while it showed no notice (#3133).
  say(`daemons ${await daemonState()}`);
  await selected(name);
  await page.goto(new URL("/settings?section=daemons", page.url()).href);
  await see(id("settings-body-account"));
  await expect(id("settings-section-account")).toHaveAttribute("aria-selected", "true");
  await expect(id("settings-section-daemons")).toHaveCount(0);
  await expect(id("settings-body-daemons")).toHaveCount(0);
  await page.goBack();
  await selected(name);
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
  // The page redeems the link when its one sign-in is pressed.
  await page.getByRole("button", { name: /Local orchestrator/ }).click();
  await see(id("desk"), 60_000);
  say("signed in; the app opens on the desk");
  await lazySettings();
  say("Settings asks for a section only when its tab is opened");
  await pickDefaults({ coordinator: "Opus", worker: "Haiku" });
  say("the default models are stored in Settings");
  await create(NAMES[0]);
  await settings(() => expect(id("coordinator-settings-worker-model")).toContainText("Model: Default (Haiku)"));
  await runs(NAMES[0]);
  await status();
  // A running session names its model alone, "Opus" or the version its CLI reported, never "Default (Opus)".
  await details(() => expect(id("coordinator-choices")).toContainText("model Opus", { timeout: 30_000 }));
  say("the first coordinator runs on its default model and takes a goal, and the list says the status");
  await noDaemons(NAMES[0]);
  say("nothing on the desk or in Settings asks for a daemon");
  await create(NAMES[1]);
  await page.reload();
  await selected(NAMES[1]);
  say("a reload keeps the second one selected");
  await hideSide(NAMES[1]);
  say("the right column stays hidden after a reload, and comes back");
  await workers();
  say("the Workers view is there");
  await id("all-sessions-entry").click();
  await see(id("overview-pane"));
  await expect(id("desk-status-connection")).toHaveText("Connected");
  await expect(id("status-bar")).toHaveCount(0);
  say("All sessions has the status in its sidebar, and no bar at its foot");
  await id("coordinators-destination").click();
  await selected(NAMES[1]);
  say("All sessions leads back to it");
  await remove(NAMES[0]);
  await id(`coordinator-row-${NAMES[1]}`).click();
  await selected(NAMES[1]);
  await runs(NAMES[1]);
  say("the second one runs and takes a goal");
  await remove(NAMES[1]);
  say("both are removed");
  await pickDefaults({ coordinator: "Default", worker: "Default" });
} catch (err) {
  console.error(`e2e-desk-browser: ${clean(err?.message ?? err)}`);
  console.error(`e2e-desk-browser: at ${clean(page.url())}`);
  console.error(`e2e-desk-browser: daemons ${await daemonState().catch((e) => `unreadable: ${clean(e.message)}`)}`);
  process.exitCode = 1;
} finally {
  await browser.close();
}
