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
  for (const id of ["composer-attach", "composer-menu", "composer-send"]) await expect(page.getByTestId("composer-box").getByTestId("composer-actions").getByTestId(id)).toBeVisible();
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

test("the indicator's effort choices open; Escape closes them", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const indicator = page.getByTestId("composer-menu");
  await pickFromComposerMenu(page, "effort");
  await expect(page.getByRole("menuitem", { name: "Max" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menuitem", { name: "Max" })).toHaveCount(0);
  await expect(indicator).toBeFocused();
  await pickFromComposerMenu(page, "effort", "max");
  await expect(indicator).toHaveAccessibleName(/Effort: Max/);
  // The keyboard returns to the indicator after a pick (Review A M1b F4).
  await expect(indicator).toBeFocused();
});

// #3521: attach and commands are icon buttons; the rest is behind the indicator, at a phone's width and a wide one.
for (const width of [390, 1280])
  test(`the composer's row is attach, commands, the indicator and Send at ${width} px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await signIn(page);
    if (width < 600) {
      await page.getByTestId("nav-toggle").click();
      await page.getByTestId("modal-drawer").getByTestId("session-row").first().click();
    } else await page.getByTestId("session-row").first().click();
    const row = page.getByTestId("composer-actions");
    await expect(row.getByRole("button")).toHaveCount(4);
    for (const name of ["Attach pictures", "Slash commands", /^Model, effort, mode and usage: /, "Send"]) await expect(row.getByRole("button", { name })).toBeVisible();
    await page.getByTestId("composer-menu").click();
    for (const item of ["model", "effort", "mode", "expand"]) await expect(page.getByTestId(`composer-menu-${item}`)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("composer-menu-model")).toHaveCount(0);
    await page.getByTestId("composer-commands").click();
    await expect(page.getByLabel("Prompt", { exact: true })).toHaveValue("/");
  });

// #1737: the model chip picks a listed model, marks the change, shows a refusal, and takes a typed name.
test("the model chip changes the model, marks it, shows a refusal, and checks a typed name", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const chip = page.getByTestId("composer-actions").getByTestId("composer-menu");
  await expect(chip).toHaveAccessibleName(/Model: Default ·/);
  await pickFromComposerMenu(page, "model", "opus");
  await expect(chip).toHaveAccessibleName(/Model: Opus ·/);
  await expect(page.getByTestId("transcript-model-changed").last()).toContainText("Model: opus");

  // A name the agent refuses: its reason, and the chip keeps the model.
  await pickFromComposerMenu(page, "model", "-other");
  const dialog = page.getByTestId("model-name");
  await dialog.getByTestId("model-name-input").fill("refuse-me");
  await dialog.getByTestId("model-name-confirm").click();
  await expect(page.getByTestId("transcript-model-refused").last()).toContainText("Model refuse-me not used: Model 'refuse-me' not found");
  await expect(chip).toHaveAccessibleName(/Model: Opus ·/);

  // A name the rule refuses is never sent: the reason shows and Use model stays off.
  await pickFromComposerMenu(page, "model", "-other");
  await dialog.getByTestId("model-name-input").fill("my model");
  await expect(dialog.getByTestId("model-name-problem")).toContainText("one word");
  await expect(dialog.getByTestId("model-name-confirm")).toBeDisabled();
  await dialog.getByTestId("model-name-input").fill("claude-sonnet-5-5");
  await dialog.getByTestId("model-name-confirm").click();
  await expect(chip).toHaveAccessibleName(/Model: Sonnet 5\.5 ·/);
});

// #2333: the composer's own commands. The mock refuses nothing here: a pick shows on the indicator.
test("/model and /effort open the indicator's choices or pick, and are not sent", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const prompt = page.getByLabel("Prompt", { exact: true });
  await prompt.fill("/model");
  await prompt.press("Enter");
  // The Enter that opened the menu picks nothing in it.
  await expect(page.getByTestId("composer-menu-model-opus")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("composer-menu-model-opus")).toHaveCount(0);
  await expect(prompt).toHaveValue("");

  await prompt.fill("/effort max");
  await prompt.press("Enter");
  await expect(page.getByTestId("composer-menu")).toHaveAccessibleName(/Effort: Max/);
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

// #3526: files dropped on the chat or pasted into it are attached, checked as picked ones are.
const PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

/** Dispatches `type` on `target` with a clipboard or drag payload of these files; answers whether it was taken. */
const hand = (target: Locator, type: "dragover" | "drop" | "paste", files: { name: string; base64: string }[], text = "") =>
  target.evaluate(
    (node, { type, files, text }) => {
      const data = new DataTransfer();
      for (const f of files) data.items.add(new File([Uint8Array.from(atob(f.base64), (c) => c.charCodeAt(0))], f.name));
      if (text) data.setData("text/plain", text);
      // Neither event's constructor takes the payload in every browser.
      const event = new Event(type, { bubbles: true, cancelable: true });
      Object.defineProperty(event, type === "paste" ? "clipboardData" : "dataTransfer", { value: data });
      return !node.dispatchEvent(event);
    },
    { type, files, text },
  );

test("files dropped on the chat or pasted are attached, removable, and refused with a reason", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const transcript = page.getByTestId("transcript-scroll");
  const prompt = page.getByLabel("Prompt", { exact: true });
  const chips = page.getByTestId("composer-picture");

  await hand(transcript, "dragover", [{ name: "drop.png", base64: PNG }]);
  await expect(page.getByTestId("drop-target")).toBeVisible();
  expect(await hand(transcript, "drop", [{ name: "drop.png", base64: PNG }])).toBe(true);
  await expect(page.getByTestId("drop-target")).toHaveCount(0);
  await expect(chips).toHaveCount(1);

  expect(await hand(prompt, "paste", [{ name: "paste.png", base64: PNG }])).toBe(true);
  await expect(chips).toHaveCount(2);
  // Text pastes as it did.
  expect(await hand(prompt, "paste", [], "words")).toBe(false);
  await page.getByRole("button", { name: "Remove paste.png" }).click();
  await expect(chips).toHaveCount(1);

  await hand(prompt, "paste", [{ name: "notes.txt", base64: "aGVsbG8=" }]);
  await expect(page.getByTestId("composer-attach-refused")).toContainText("notes.txt was not attached");
  await hand(transcript, "drop", [{ name: "big.png", base64: Buffer.concat([Buffer.from(PNG, "base64"), Buffer.alloc(3_800_000)]).toString("base64") }]);
  await expect(page.getByTestId("composer-attach-refused")).toContainText("big.png was not attached: a picture can be at most 3.75 MB.");
  await expect(chips).toHaveCount(1);

  await prompt.fill("with a picture");
  await page.getByTestId("composer-send").click();
  await expect(page.getByTestId("transcript-attachments").last()).toContainText("drop.png");
  await expect(chips).toHaveCount(0);
});

