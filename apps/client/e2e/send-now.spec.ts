// #3218: a message that waits is sent now, during the turn, against the mock; the last case is the same against a
// real orchestrator, daemon and stand-in agent. The mock keeps a message handed over until the test pushes the next input.
import { writeFileSync } from "node:fs";
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { dialRealOrchestrator, menuHasFocus, queueControl, REAL, signIn } from "./helpers";

const SESSION = "d1-p1-l1-s1";
const mock = (page: Page, fn: string, ...args: unknown[]) =>
  page.evaluate(([f, a]) => (globalThis as unknown as { __micoldMock: Record<string, (...x: unknown[]) => unknown> }).__micoldMock[f as string]!(...(a as unknown[])), [fn, args] as const);
const waits = (id: number, text: string, more: object = {}) => ({ id, text, pictures: [], ...more });
const goes = (id: number, text: string, when = "next_pause") => ({ ...waits(id, text), when });
const BUSY = { phase: "busy", turn: 7, stop: "none" };
const IDLE = { phase: "idle" };
const THREE = [waits(1, "first"), waits(2, "second"), waits(3, "third")];
const push = (page: Page, turn: object, queue: object[], { hold = false, handed = [] as object[] } = {}) => mock(page, "setSessionInput", SESSION, { turn, hold, queue, handed });
const button = (page: Page, name: string | RegExp) => page.getByRole("button", { name, exact: true });
const prompt = (page: Page) => page.getByLabel("Prompt", { exact: true });
const waiting = (page: Page) => page.getByTestId("queue-row");
const handed = (page: Page) => page.getByTestId("handed-row");
const transcript = (page: Page) => page.getByTestId("transcript-scroll");

/** The same, from a daemon that knows **Interrupt and send now** (US3). */
const interruptible = (page: Page, turn: object, queue: object[], { handed = [] as object[] } = {}) => mock(page, "setSessionInput", SESSION, { turn, hold: false, queue, handed, interrupt_and_send: true });
const warning = (page: Page) => page.getByTestId("queue-interrupt-dialog");
/** Opens the warning from the menu of the message `name`, with the keyboard. */
async function interruptFor(page: Page, name: string): Promise<void> {
  await byKeyboard(page, `More actions: ${name}`);
  const item = page.getByRole("menuitem", { name: "Interrupt and send now", exact: true });
  await item.focus();
  await page.keyboard.press("Enter");
  await expect(warning(page)).toContainText("The command or subagent that runs now is cancelled, and its unfinished work may be lost.");
}
/** `running`: a command of the session has no result yet. */
async function open(page: Page, { running = false } = {}): Promise<void> {
  await signIn(page);
  if (running) await mock(page, "seedToolEdgeCases", SESSION);
  if ((page.viewportSize()?.width ?? 1280) < 600) await page.getByTestId("nav-toggle").click();
  await page.getByTestId("session-row").first().click();
  await expect(transcript(page)).toBeVisible();
}
/** Gives the control the focus and presses Enter, as a keyboard user does. */
async function byKeyboard(page: Page, name: string): Promise<void> {
  await button(page, name).focus();
  await page.keyboard.press("Enter");
}

for (const width of [1280, 390]) {
  test.describe(`at ${width} px`, () => {
    test.use({ viewport: { width, height: 800 } });

    test("US1: a message sent now is shown apart until the agent received it, and the focus goes on", async ({ page }) => {
      await open(page, { running: true });
      await push(page, BUSY, THREE);
      await byKeyboard(page, "Send now: third");
      await expect(handed(page)).toHaveText(["third"]);
      await expect(waiting(page)).toHaveCount(2);
      await expect(page.getByTestId("handed-says")).toHaveText("The worker receives this when its current command finishes.");
      await expect(handed(page).getByRole("button")).toHaveCount(0);
      // It was the last row.
      await expect(prompt(page)).toBeFocused();
      await byKeyboard(page, "Send now: first");
      await expect(handed(page)).toHaveText(["third", "first"]);
      await expect(button(page, "Send now: second")).toBeFocused();
      await expect(page.getByText("1 message waits")).toBeVisible();
      await expect(page.getByTestId("queue-divider")).toBeVisible();
      // The command returned: the agent has both, and the other one still waits.
      await mock(page, "addPrompts", SESSION, ["third", "first"]);
      await push(page, BUSY, [waits(2, "second")]);
      await expect(handed(page)).toHaveCount(0);
      await expect(waiting(page)).toHaveCount(1);
      await expect(transcript(page).getByText("third", { exact: true })).toHaveCount(1);
      await expect(transcript(page).getByText("first", { exact: true })).toHaveCount(1);
    });

    test("US1.5: from a queue on hold with no turn open one message goes at once and the others stay", async ({ page }) => {
      await open(page);
      await push(page, IDLE, THREE, { hold: true });
      await expect(button(page, "Send all now")).toHaveCount(0);
      await byKeyboard(page, "Send now: second");
      await expect(transcript(page)).toContainText("Echo: second");
      await expect(waiting(page)).toHaveText([/first/, /third/]);
      await expect(page.getByText("On hold")).toBeVisible();
      await expect(button(page, "Send now: third")).toBeFocused();
    });

    test("US2: all are sent now in their order, and a command that needs the turn's end keeps waiting", async ({ page }) => {
      await open(page);
      await push(page, BUSY, [...THREE, waits(4, "/compact", { between_turns: true })], { hold: true });
      await byKeyboard(page, "Send all now");
      await expect(handed(page)).toHaveText(["first", "second", "third"]);
      await expect(page.getByTestId("handed-says")).toHaveText("The worker receives this at its next pause.");
      await expect(waiting(page)).toHaveCount(1);
      await expect(waiting(page)).toContainText("This command can only be sent between turns.");
      await expect(button(page, "Send now: /compact")).toHaveCount(0);
      await expect(button(page, "Send all now")).toHaveCount(0);
      await expect(prompt(page)).toBeFocused();
      await push(page, BUSY, [], { handed: [goes(1, "first"), goes(2, "second")] });
      await expect(page.getByText("2 messages on their way")).toBeVisible();
      await expect(page.getByText("On hold")).toHaveCount(0);
    });

    test("US4: what the agent took with it waits again, marked, and can be edited and removed", async ({ page }) => {
      await open(page);
      await push(page, { ...BUSY, stop: "overdue" }, [waits(2, "second")], { handed: [goes(1, "first", "next")] });
      await button(page, "Stop the session").click();
      await expect(waiting(page)).toHaveCount(2);
      await expect(waiting(page).first()).toContainText("The worker may not have received this message.");
      await expect(waiting(page).first().getByTestId("queue-unsure")).toBeVisible();
      await expect(page.getByText("On hold")).toBeVisible();
      await expect(button(page, "Send now: first")).toHaveCount(0);
      // The agent runs again: nothing is sent until the user acts.
      await push(page, IDLE, [waits(1, "first", { unsure: true }), waits(2, "second")], { hold: true });
      await expect(button(page, "Send now: first")).toBeEnabled();
      await (await queueControl(page, "Edit message: first")).click();
      await page.getByLabel("Waiting message").fill("better");
      await byKeyboard(page, "Save");
      await expect(waiting(page).first()).toContainText("better");
      await expect(page.getByTestId("queue-unsure")).toHaveCount(0);
      await (await queueControl(page, "Remove message: better")).click();
      await button(page, "Remove").click();
      await expect(waiting(page)).toHaveText([/second/]);
    });

    test("US3: the warning comes first, cancelling it changes nothing, and confirming it sends the message", async ({ page }) => {
      await open(page, { running: true });
      await interruptible(page, BUSY, THREE);
      await interruptFor(page, "second");
      await button(page, "Cancel").click();
      await expect(warning(page)).toHaveCount(0);
      await expect(waiting(page)).toHaveText([/first/, /second/, /third/]);
      await expect(button(page, "Stop")).toBeVisible();
      await expect(button(page, "More actions: second")).toBeFocused();
      await interruptFor(page, "second");
      await button(page, "Interrupt and send").click();
      await expect(warning(page)).toHaveCount(0);
      await expect(transcript(page)).toContainText("The turn was stopped before it finished.");
      await expect(transcript(page).getByText("second", { exact: true })).toHaveCount(1);
      await expect(waiting(page)).toHaveText([/first/, /third/]);
      await expect(page.getByText("On hold")).toBeVisible();
    });

    test("US3.4: a handed-over message offers it too, but not the one the turn was started for", async ({ page }) => {
      await open(page, { running: true });
      await interruptible(page, BUSY, [], { handed: [goes(1, "first", "next")] });
      await expect(handed(page)).toHaveText(["first"]);
      await expect(handed(page).getByRole("button")).toHaveCount(0);
      await interruptible(page, BUSY, [], { handed: [goes(1, "first")] });
      await interruptFor(page, "first");
      await button(page, "Interrupt and send").click();
      await expect(handed(page)).toHaveCount(0);
      await expect(transcript(page).getByText("first", { exact: true })).toHaveCount(1);
    });

    test("US3.5: a turn that ended while the warning was open is not interrupted, nor the next one", async ({ page }) => {
      await open(page);
      await interruptible(page, BUSY, THREE);
      await interruptFor(page, "second");
      await interruptible(page, { ...BUSY, turn: 8 }, THREE);
      await button(page, "Interrupt and send").click();
      await expect(page.getByTestId("queue-notice")).toContainText("The turn had already ended. Nothing was interrupted.");
      await expect(waiting(page)).toHaveText([/first/, /second/, /third/]);
      await expect(button(page, "Stop")).toBeVisible();
      await expect(page.getByText("On hold")).toHaveCount(0);
    });

    test("the focus stays with a message that is not removed after all", async ({ page }) => {
      await open(page);
      await push(page, BUSY, THREE);
      const control = await queueControl(page, "Remove message: second");
      await control.focus();
      await page.keyboard.press("Enter");
      await expect(button(page, "Remove")).toBeVisible();
      await byKeyboard(page, "Cancel");
      await expect(button(page, "Remove")).toHaveCount(0);
      await expect(button(page, width < 600 ? "More actions: second" : "Remove message: second")).toBeFocused();
    });

    test("US4.5: after a stop the handed-over message says that it comes next", async ({ page }) => {
      await open(page);
      await mock(page, "ignoreStops");
      await push(page, BUSY, [waits(2, "second")], { handed: [goes(1, "first")] });
      await byKeyboard(page, "Stop");
      await expect(page.getByTestId("handed-says")).toHaveText("The worker receives this next.");
    });

    test("the rows, their menu and the sentences read well in both themes, and nothing is wider than the page", async ({ page }) => {
      await open(page, { running: true });
      await push(page, BUSY, [waits(2, "second ".repeat(30), { unsure: true }), waits(3, "/compact", { between_turns: true })], { handed: [goes(1, "first ".repeat(30))], hold: true });
      for (const colorScheme of ["light", "dark"] as const) {
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        const seen = await new AxeBuilder({ page }).include('[data-testid="queue-card"]').withRules(["color-contrast", "button-name"]).analyze();
        expect(seen.violations.map((v) => v.id)).toEqual([]);
      }
      const sizes = await page.getByTestId("queue-card").getByRole("button", { name: /^(Send now|Edit message|More actions)/ }).evaluateAll((all) => all.map((n) => n.getBoundingClientRect()).map((r) => Math.min(r.width, r.height)));
      expect(sizes.length).toBeGreaterThan(2);
      for (const size of sizes) expect(size).toBeGreaterThanOrEqual(40);
      expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
    });
  });
}

test("on a phone the menu gives the focus back when it closes without a choice", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 });
  await open(page);
  await push(page, BUSY, THREE);
  await byKeyboard(page, "More actions: second");
  await menuHasFocus(page.getByTestId("queue-edit-open"));
  await expect(page.getByRole("menuitem")).toHaveText([/Edit message: second/, /Take back into the prompt: second/, /Remove message: second/]);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("menuitem")).toHaveCount(0);
  await expect(button(page, "More actions: second")).toBeFocused();
});

test("US4.4: a message that another window sent or removed is not sent, and the card says so", async ({ page }) => {
  await open(page);
  await push(page, BUSY, THREE);
  await button(page, "Send now: first").evaluate((n) => {
    // The press reaches the service after the other window's change, which this page has not heard of.
    const control = (globalThis as unknown as { __micoldMock: { setSessionInput(s: string, i: unknown): void } }).__micoldMock;
    control.setSessionInput("d1-p1-l1-s1", { turn: { phase: "busy", turn: 7, stop: "none" }, hold: false, queue: [{ id: 2, text: "second", pictures: [] }], handed: [] });
    (n as HTMLElement).click();
  });
  await expect(page.getByTestId("queue-notice")).toContainText("That message was already sent or removed.");
  await expect(waiting(page)).toHaveText([/second/]);
  await expect(button(page, "Send now: second")).toBeFocused();
});

test("a refused Send all now keeps the focus on its button", async ({ page }) => {
  await open(page);
  await push(page, BUSY, [waits(1, "/compact", { between_turns: true }), waits(2, "/clear", { between_turns: true })]);
  await byKeyboard(page, "Send all now");
  await expect(page.getByTestId("queue-notice")).toContainText("The worker can take this command only between turns.");
  await expect(button(page, "Send all now")).toBeFocused();
});

test("a daemon that does not know Send now offers none of it", async ({ page }) => {
  await open(page);
  await mock(page, "setSessionInput", SESSION, { turn: BUSY, hold: false, queue: THREE });
  await expect(waiting(page)).toHaveCount(3);
  await expect(page.getByRole("button", { name: /^Send (now|all now)/ })).toHaveCount(0);
});

// `crates/micold-orchestrator/tests/orchestrator/send_now_e2e.rs` plays the agent and runs this with
// `playwright.real.config.ts`: its command returns once the message shows as handed over.
test("against a real orchestrator: a message sent now is in the transcript once the command returned", async ({ page }) => {
  test.skip(!REAL, "send_now_e2e.rs runs this one");
  await dialRealOrchestrator(page, REAL!);
  await page.goto("/sessions");
  await page.getByTestId("session-row").filter({ hasText: "Structured" }).click();
  for (const text of ["m1", "q1"]) {
    await prompt(page).fill(text);
    await page.getByTestId("composer-send").click();
    await expect(prompt(page)).toHaveValue("");
  }
  await expect(waiting(page)).toHaveText([/q1/]);
  await byKeyboard(page, "Send now: q1");
  // The row holds its menu (Interrupt and send now), whose icon is a glyph in its text.
  await expect(handed(page)).toHaveText([/^q1/]);
  await expect(page.getByTestId("handed-says")).toHaveText("The worker receives this when its current command finishes.");
  await expect(transcript(page).getByText("q1", { exact: true })).toHaveCount(0);
  writeFileSync(process.env.MICOLD_REAL_SEEN!, "");
  await expect(transcript(page).getByText("q1", { exact: true })).toHaveCount(1);
  await expect(page.getByTestId("queue-card")).toHaveCount(0);
});
