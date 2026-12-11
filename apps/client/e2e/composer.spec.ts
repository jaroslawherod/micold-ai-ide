// 2174 T026 (US8 scenarios 2-3, FR-027, FR-028): in an agent session the composer stays at the bottom
// of the pane while a long transcript scrolls above it; the effort chip sits beside Send, with the
// send hint. The mock's first session of a location is an agent session (fixture.ts).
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

  // The effort chip opens from the "+" menu below the bar; the hint shows while the field is focused.
  await pickFromComposerMenu(page, "effort");
  await expect(page.getByTestId("composer-actions").getByTestId("effort-chip")).toBeVisible();
  await expect(page.getByTestId("composer-bar").getByTestId("composer-send")).toBeVisible();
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
  await pickFromComposerMenu(page, "effort");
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

// #2296 US4: the "+" menu holds attach, slash commands, mode, effort and expand; today Send has no chevron.
test("the + menu lists the composer's actions and Send has no options chevron", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await page.getByTestId("composer-menu").click();
  for (const item of ["attach", "commands", "mode", "effort", "expand"]) await expect(page.getByTestId(`composer-menu-${item}`)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("composer-menu-attach")).toHaveCount(0);
  await expect(page.getByTestId("composer-send-options")).toHaveCount(0);
  await expect(page.getByTestId("composer-bar").getByTestId("composer-expand")).toBeVisible();
  // Slash commands from the menu open the command list.
  await pickFromComposerMenu(page, "commands");
  await expect(page.getByLabel("Prompt", { exact: true })).toHaveValue("/");
});

// #2351 US1 (T022, T023) and US2 (T036): the `/` menu lists the session's own commands; a session that
// has reported none shows the fixed list. The mock's first session reports its list (fixture.ts).
type Command = { name: string; kind: string; description?: string; terminal_only?: string };
const setCommands = (page: Page, commands: Command[] | null) =>
  page.evaluate(
    (c) => (globalThis as unknown as { __micoldMock: { setSessionCommands(s: string, c: unknown): void } }).__micoldMock.setSessionCommands("d1-p1-l1-s1", c),
    commands,
  );
const menuRows = (page: Page) => page.getByTestId("command-palette").getByRole("menuitem");
const prompt = (page: Page) => page.getByLabel("Prompt", { exact: true });

test("the / menu lists the session's own skills and narrows, picks and sends them (US1-1 to US1-4)", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await prompt(page).fill("/");
  await expect(page.getByTestId("command-row-speckit-autopilot")).toContainText("Run a feature end to end");
  await expect(page.getByTestId("command-row-orchestrator-bot")).toContainText("Organize work across projects and worktrees");
  await expect(page.getByTestId("command-row-model")).toHaveCount(0);
  await prompt(page).fill("/spe");
  await expect(menuRows(page)).toHaveCount(1);
  await page.keyboard.press("Enter");
  await expect(prompt(page)).toHaveValue("/speckit-autopilot ");
  await expect(page.getByTestId("command-palette")).toHaveCount(0);
  await prompt(page).pressSequentially("#2351");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect(page.getByTestId("transcript-scroll")).toContainText("/speckit-autopilot #2351");
});

test("the / menu marks a command Claude Code keeps to its terminal, shows both review rows, and sends an unknown name as typed (US1-5, US1-6)", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await prompt(page).fill("/doc");
  await expect(page.getByTestId("command-row-doctor")).toContainText("Claude Code runs this command only in its terminal.");
  await prompt(page).fill("/doctor");
  await page.keyboard.press("Enter");
  await expect(page.getByText("/doctor needs Claude Code's terminal and was not sent. Claude Code runs this command only in its terminal.")).toBeVisible();
  await expect(prompt(page)).toHaveValue("/doctor");
  await prompt(page).fill("/rev");
  await expect(page.getByTestId("command-row-review")).toHaveCount(2);
  await expect(page.getByTestId("command-row-review").nth(0)).toContainText("skill");
  await expect(page.getByTestId("command-row-review").nth(1)).toContainText("custom command");
  await prompt(page).fill("/zzz");
  await expect(menuRows(page)).toHaveCount(0);
  await expect(page.getByText("No command matches. The text is sent as typed.")).toBeVisible();
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect(page.getByTestId("transcript-scroll")).toContainText("/zzz");
});

test("in a long list the arrow keys keep the highlighted row in the menu's view (edge case Long lists)", async ({ page }) => {
  await signIn(page);
  const many = Array.from({ length: 40 }, (_, i) => ({ name: `skill-${String(i).padStart(2, "0")}`, kind: "skill", description: `Skill number ${i}` }));
  await setCommands(page, many);
  await page.getByTestId("session-row").first().click();
  await prompt(page).fill("/");
  await expect(menuRows(page)).toHaveCount(40);
  for (let i = 0; i < 39; i++) await page.keyboard.press("ArrowDown");
  const last = page.getByTestId("command-row-skill-39");
  await expect(last).toHaveAttribute("aria-selected", "true");
  const list = page.getByTestId("command-list");
  await expect
    .poll(async () => {
      const [row, port] = [await last.boundingBox(), await list.boundingBox()];
      return !!row && !!port && row.y >= port.y - 1 && row.y + row.height <= port.y + port.height + 1;
    })
    .toBe(true);
  expect(await list.evaluate((el) => el.scrollTop > 0)).toBe(true);
});

test("a session that reported no list shows today's fixed rows and refuses /config as today (US2-1, US2-3)", async ({ page }) => {
  await signIn(page);
  await setCommands(page, null);
  await page.getByTestId("session-row").first().click();
  await prompt(page).fill("/");
  await expect(menuRows(page)).toHaveText(["/clear", "/compact", "/context", "/init", "/usage", /^\/config/, /^\/mcp/, /^\/agents/, /^\/login/, /^\/logout/]);
  await prompt(page).fill("/config");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect(page.getByText("/config needs Claude Code's terminal and was not sent. Its settings screen is interactive and needs the terminal.")).toBeVisible();
});
