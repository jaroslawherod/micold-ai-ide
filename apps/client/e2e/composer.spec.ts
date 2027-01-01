// 2174 T026 (US8 scenarios 2-3, FR-027, FR-028): in an agent session the composer stays at the bottom
// of the pane while a long transcript scrolls above it; the controls are in the message box's row (#3030), with the
// send hint above it. The mock's first session of a location is an agent session (fixture.ts).
import { expect, test, type Locator, type Page } from "@playwright/test";
import { pickFromComposerMenu, signIn } from "./helpers";

const inViewport = async (page: Page, el: Locator) => {
  const box = await el.boundingBox();
  const height = page.viewportSize()!.height;
  return !!box && box.y >= 0 && box.y + box.height <= height;
};

test("the composer stays in the viewport while a long transcript scrolls", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const composer = page.getByTestId("composer");
  await expect(composer).toBeVisible();
  // A prompt of 120 lines makes the transcript far taller than the pane.
  const long = Array.from({ length: 120 }, (_, i) => `line ${i + 1}`).join("\n");
  await page.getByLabel("Prompt", { exact: true }).fill(long);
  await page.getByRole("button", { name: "Send", exact: true }).click();
  const scroll = page.getByTestId("transcript-scroll");
  await expect(scroll).toContainText("line 120");
  expect(await scroll.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true);
  expect(await inViewport(page, composer)).toBe(true);
  // The transcript follows the newest entry after a send (Review A M1b F2).
  await expect.poll(() => scroll.evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight)).toBeLessThanOrEqual(48);

  await scroll.evaluate((el) => (el.scrollTop = 0));
  expect(await inViewport(page, composer)).toBe(true);
  await scroll.evaluate((el) => (el.scrollTop = el.scrollHeight));
  expect(await inViewport(page, composer)).toBe(true);

  // Every control is in the box's row (#2344 FR-001, #3030, #2381 M5.4); the hint shows while the field is focused.
  for (const id of ["model-chip", "effort-chip", "composer-send"]) await expect(page.getByTestId("composer-box").getByTestId("composer-actions").getByTestId(id)).toBeVisible();
  await page.getByLabel("Prompt", { exact: true }).focus();
  await expect(page.getByTestId("composer-hint")).toHaveText(/^Enter to send, (Alt|Option)\+Enter for a new line$/);
});

test("in a short window the session pane scrolls as a whole, so Send stays reachable", async ({ page }) => {
  // Review A M1b F3: below the session's least height nothing is cut off.
  await page.setViewportSize({ width: 1280, height: 420 });
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const pane = page.getByTestId("session-scroll");
  await expect(page.getByTestId("composer")).toBeAttached();
  expect(await pane.evaluate((el) => el.scrollHeight > el.clientHeight)).toBe(true);
  await page.getByTestId("composer-send").scrollIntoViewIfNeeded();
  expect(await inViewport(page, page.getByTestId("composer-send"))).toBe(true);
});

test("the effort chip opens its choices; Escape closes them", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const chip = page.getByTestId("effort-chip");
  await chip.click();
  await expect(page.getByRole("menuitem", { name: "Max" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menuitem", { name: "Max" })).toHaveCount(0);
  await expect(chip).toBeFocused();
  await chip.click();
  await page.getByRole("menuitem", { name: "Max" }).click();
  await expect(chip).toHaveText("Effort: Max");
  // The keyboard returns to the chip after a pick (Review A M1b F4; closes TDD-F3's ChoiceChip case).
  await expect(chip).toBeFocused();
});

// #2381 M5.4 (R-COMP-1), #3030: with room for them every action is in the message box's row; today Send has no chevron.
test("the composer's row holds its actions and Send has no options chevron", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const row = page.getByTestId("composer-actions");
  for (const id of ["model-chip", "mode-chip", "effort-chip", "composer-attach", "composer-commands", "composer-expand", "composer-send"]) await expect(row.getByTestId(id)).toBeVisible();
  await expect(page.getByTestId("composer-menu")).toHaveCount(0);
  await expect(page.getByTestId("composer-send-options")).toHaveCount(0);
  // Commands opens the command list.
  await page.getByTestId("composer-commands").click();
  await expect(page.getByLabel("Prompt", { exact: true })).toHaveValue("/");
});

// #2296 US4, #3030: a narrow box's "+" menu holds attach, slash commands, mode, effort and expand; Send has no chevron.
test("the + menu lists the composer's actions and Send has no options chevron", async ({ page }) => {
  await page.setViewportSize({ width: 800, height: 800 });
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await page.getByTestId("composer-menu").click();
  for (const item of ["attach", "commands", "mode", "effort", "expand"]) await expect(page.getByTestId(`composer-menu-${item}`)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("composer-menu-attach")).toHaveCount(0);
  await expect(page.getByTestId("composer-send-options")).toHaveCount(0);
  // Slash commands from the menu open the command list.
  await pickFromComposerMenu(page, "commands");
  await expect(page.getByLabel("Prompt", { exact: true })).toHaveValue("/");
});

// #1737: the model chip picks a listed model, marks the change, shows a refusal, and takes a typed name.
test("the model chip changes the model, marks it, shows a refusal, and checks a typed name", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const chip = page.getByTestId("composer-actions").getByTestId("model-chip");
  await expect(chip).toHaveAccessibleName("Model: Default");
  await chip.click();
  await page.getByTestId("model-chip-opus").click();
  await expect(chip).toHaveAccessibleName("Model: Opus");
  await expect(page.getByTestId("transcript-model-changed").last()).toContainText("Model: opus");

  // A name the agent refuses: its reason, and the chip keeps the model.
  await chip.click();
  await page.getByTestId("model-chip--other").click();
  const dialog = page.getByTestId("model-name");
  await dialog.getByTestId("model-name-input").fill("refuse-me");
  await dialog.getByTestId("model-name-confirm").click();
  await expect(page.getByTestId("transcript-model-refused").last()).toContainText("Model refuse-me not used: Model 'refuse-me' not found");
  await expect(chip).toHaveAccessibleName("Model: Opus");

  // A name the rule refuses is never sent: the reason shows and Use model stays off.
  await chip.click();
  await page.getByTestId("model-chip--other").click();
  await dialog.getByTestId("model-name-input").fill("my model");
  await expect(dialog.getByTestId("model-name-problem")).toContainText("one word");
  await expect(dialog.getByTestId("model-name-confirm")).toBeDisabled();
  await dialog.getByTestId("model-name-input").fill("claude-sonnet-5-5");
  await dialog.getByTestId("model-name-confirm").click();
  await expect(chip).toHaveAccessibleName("Model: Sonnet 5.5");
});

// #2333: the composer's own commands. The mock refuses nothing here: a pick shows on the chip.
test("/model and /effort open the chips' choices or pick, and are not sent", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const prompt = page.getByLabel("Prompt", { exact: true });
  await prompt.fill("/model");
  await prompt.press("Enter");
  // The Enter that opened the menu picks nothing in it.
  await expect(page.getByTestId("model-chip-opus")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("model-chip-opus")).toHaveCount(0);
  await expect(prompt).toHaveValue("");

  await prompt.fill("/effort max");
  await prompt.press("Enter");
  await expect(page.getByTestId("effort-chip")).toHaveText("Effort: Max");
  await expect(prompt).toHaveValue("");
  await expect(page.getByTestId("transcript-scroll")).not.toContainText("/effort");
});

// #2351: the `/` menu lists the session's own commands and follows what it reports.
const skill = (name: string, description?: string) => ({ name, kind: "skill", ...(description ? { description } : {}) });

const reportCommands = (page: Page, commands: object[]) =>
  page.evaluate((list) => (globalThis as unknown as { __micoldMock: { reportCommands(session: string, commands: object[]): void } }).__micoldMock.reportCommands("d1-p1-l1-s1", list), commands);

/** Opens the mock's first session, after it reported `commands` (none: nothing). */
async function openReporting(page: Page, commands?: object[]) {
  await signIn(page);
  if (commands) await reportCommands(page, commands);
  await page.getByTestId("session-row").first().click();
  return page.getByLabel("Prompt", { exact: true });
}

const menuRows = (page: Page) => page.getByTestId("command-palette").getByRole("menuitem");

test("/ lists the session's own commands, which can be narrowed, picked and sent", async ({ page }) => {
  const prompt = await openReporting(page, [
    { name: "doctor", kind: "built_in", terminal_only: "cli" },
    { name: "review", kind: "custom" },
    skill("speckit-autopilot", "Run a feature end to end"),
    skill("review"),
    { name: "model", kind: "app" },
  ]);
  await prompt.fill("/");
  await expect(menuRows(page)).toHaveText([/^\/review\s*skill/, /^\/speckit-autopilot\s*skill\s*Run a feature end to end/, /^\/review\s*custom command/, /^\/doctor\s*built-in/]);

  await prompt.fill("/doctor");
  await prompt.press("Enter");
  await expect(prompt).toHaveValue("/doctor");
  await expect(page.getByTestId("composer-notes")).toContainText("/doctor needs Claude Code's terminal and was not sent.");

  await prompt.fill("/spe");
  await expect(menuRows(page)).toHaveCount(1);
  await prompt.press("Enter");
  await expect(prompt).toHaveValue("/speckit-autopilot ");
  await prompt.pressSequentially("#2351");
  await prompt.press("Enter");
  await expect(page.getByTestId("transcript-scroll")).toContainText("/speckit-autopilot #2351");
});

test("the arrows keep the highlighted command of a long list in view", async ({ page }) => {
  const prompt = await openReporting(page, Array.from({ length: 40 }, (_, i) => skill(`skill-${String(i).padStart(2, "0")}`, "Does a thing")));
  await prompt.fill("/");
  await prompt.press("ArrowUp");
  await expect(page.getByTestId("command-row-skill-39")).toBeInViewport();
});

test("the open menu follows the session's list, which stays that session's own", async ({ page }) => {
  const prompt = await openReporting(page);
  await prompt.fill("/");
  await expect(page.getByTestId("command-row-compact")).toBeVisible();

  await reportCommands(page, [skill("old-skill")]);
  await expect(menuRows(page)).toHaveText([/old-skill/], { timeout: 2000 });
  await reportCommands(page, [skill("new-skill")]);
  await expect(menuRows(page)).toHaveText([/new-skill/], { timeout: 2000 });

  // Another session has reported nothing; this one's list is there when it is opened again.
  await page.goBack();
  await page.getByTestId("session-row").filter({ hasText: "session 11" }).click();
  await prompt.fill("/");
  await expect(page.getByTestId("command-row-compact")).toBeVisible();
  await expect(page.getByTestId("command-row-new-skill")).toHaveCount(0);
  await page.goBack();
  await page.getByTestId("session-row").first().click();
  await prompt.fill("/");
  await expect(menuRows(page)).toHaveText([/new-skill/]);
});
