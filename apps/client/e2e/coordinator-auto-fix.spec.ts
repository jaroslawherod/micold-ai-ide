// #3072 US2, US3 (T039): the switch, a task's override and the question for the user's go-ahead, with the
// keyboard, with touch and as a viewer, against the fake backend. The last case is the same question against
// a real orchestrator and daemon.
import { expect, test, type Page } from "@playwright/test";
import { boardTask, createCoordinator, dialRealOrchestrator, openDeskPart, provisionMock, pushChange, signInToDesk, withCoordinatorSettings } from "./helpers";

const WIDE = { width: 1280, height: 900 };
const PHONE = { width: 360, height: 800 };

const waiting = boardTask("a", "ci", 0, { unit: "u1", blocks: [{ cause: "go_ahead" }], go_ahead: { since: 1_700_000_000 } });
const goAheadQuestion = {
  kind: "upsert",
  entity: {
    type: "question",
    value: {
      request_id: "rq-go",
      coordinator: "coord-1",
      asker_session: "u1-s",
      asker_unit: "u1",
      subject: "Let the worker fix task a?",
      body: "",
      options: ["Go on", "Leave it"],
      escalated: true,
      user_only: true,
      status: "pending",
      created_at: 1_700_000_000,
      go_ahead: { task: "a", title: "task a", prs: [{ pr: "acme-org/app#7", head: "abc1234", url: "https://github.com/acme-org/app/pull/7", failed: true, conflict: true, base: "main", checks: [{ name: "build" }] }] },
    },
  },
};

const taskSwitch = (page: Page) => page.getByRole("switch", { name: /^Fix automatically: task a\./ });
/** The task's switch is in the dialog of its card's Settings button. */
const openTaskSettings = (page: Page) => page.getByRole("button", { name: "Settings: task a", exact: true }).click();

async function desk(page: Page, size = WIDE) {
  await page.setViewportSize(size);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signInToDesk(page);
  await createCoordinator(page, "fix-c");
}

async function asked(page: Page, size = WIDE) {
  await desk(page, size);
  await pushChange(page, waiting);
  await pushChange(page, goAheadQuestion);
  const card = page.getByTestId("question-rq-go").first();
  await expect(card).toContainText("acme-org/app#7");
  await expect(card).toContainText("build");
  await expect(card).toContainText("It conflicts with main.");
  return card;
}

test("the switch is set with the keyboard in two presses, and the tasks that follow it say so", async ({ page }) => {
  await desk(page);
  await pushChange(page, boardTask("a", "ci", 0));
  await withCoordinatorSettings(page, async () => {
    const toggle = page.getByRole("switch", { name: "Fix failed checks and conflicts automatically" });
    await expect(toggle).toBeChecked();
    await toggle.focus();
    await page.keyboard.press("Space");
    await expect(toggle).not.toBeChecked();
  });
  await openDeskPart(page, "kanban");
  await openTaskSettings(page);
  const own = taskSwitch(page);
  await expect(own).not.toBeChecked();
  await expect(own).toHaveAccessibleName("Fix automatically: task a. Inherited from the coordinator");
});

test("a task's own value is set in its settings, and back again, with the keyboard", async ({ page }) => {
  await desk(page);
  await pushChange(page, boardTask("a", "ci", 0));
  await openDeskPart(page, "kanban");
  await page.getByRole("button", { name: "Settings: task a", exact: true }).focus();
  await page.keyboard.press("Enter");
  const own = taskSwitch(page);
  await own.focus();
  await page.keyboard.press("Space");
  await expect(own).not.toBeChecked();
  await expect(own).toHaveAccessibleName("Fix automatically: task a. Overridden for this task");
  await page.getByRole("button", { name: "Use coordinator's setting: task a" }).focus();
  await page.keyboard.press("Enter");
  await expect(own).toBeChecked();
  await expect(own).toBeFocused();
});

test("Go on is one press with the keyboard, and the task is its worker's again", async ({ page }) => {
  const card = await asked(page);
  await card.getByRole("button", { name: "Answer Go on" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("question-rq-go")).toHaveCount(0);
  await openDeskPart(page, "kanban");
  await expect(page.getByTestId("task-a")).toBeVisible();
  await expect(page.getByTestId("task-block-a-go_ahead")).toHaveCount(0);
});

test("Leave it keeps the task waiting and says who left it", async ({ page }) => {
  const card = await asked(page);
  await card.getByRole("button", { name: "Answer Leave it" }).click();
  await openDeskPart(page, "kanban");
  await expect(page.getByTestId("task-block-a-go_ahead")).toContainText("left it; turn on Fix automatically");
});

test("a viewer reads the question and the values, and changes none", async ({ page }) => {
  const card = await asked(page);
  await provisionMock(page, "setRole", "viewer");
  await expect(card.getByRole("button", { name: "Answer Go on" })).toHaveCount(0);
  await expect(card.getByRole("button", { name: "Answer Leave it" })).toHaveCount(0);
  await withCoordinatorSettings(page, () => expect(page.getByRole("switch", { name: "Fix failed checks and conflicts automatically" })).toBeDisabled());
  await openDeskPart(page, "kanban");
  await openTaskSettings(page);
  await expect(taskSwitch(page)).toBeDisabled();
});

test.describe("on a touch phone", () => {
  test.use({ hasTouch: true });

  test("Go on is one tap", async ({ page }) => {
    const card = await asked(page, PHONE);
    await card.getByRole("button", { name: "Answer Go on" }).tap();
    await expect(page.getByTestId("question-rq-go")).toHaveCount(0);
  });

  test("the switch and what it says are inside the window", async ({ page }) => {
    await desk(page, PHONE);
    await withCoordinatorSettings(page, async () => {
      const box = (await page.getByTestId("coordinator-settings").boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(PHONE.width);
    });
  });

  // The Board is two presses from the chat (menu, Board). On a phone it shows one column, TODO first, so a
  // task in a later phase takes one press for its column, then one for its settings (#3247).
  test("a task's own value is set on a phone", async ({ page }) => {
    await desk(page, PHONE);
    await pushChange(page, boardTask("a", "ci", 0));
    await page.getByTestId("desk-menu").tap();
    await page.getByTestId("desk-open-board").tap();
    await page.locator('[data-testid$="-show-ci"]').tap();
    await page.getByTestId("task-settings-a").tap();
    await taskSwitch(page).tap();
    await expect(taskSwitch(page)).not.toBeChecked();
    await page.getByTestId("task-auto-fix-a-reset").tap();
    await expect(taskSwitch(page)).toBeChecked();
    await page.getByText("Inherited from the coordinator").tap();
    await expect(taskSwitch(page)).not.toBeChecked();
  });
});

// The same question over the real protocol: `crates/micold-orchestrator/tests/hold_and_first/auto_fix_e2e.rs`
// makes a task wait, runs this with `playwright.real.config.ts` and then looks at the task.
const REAL = process.env.MICOLD_REAL_ORCHESTRATOR;
test("against a real orchestrator and daemon: go on", async ({ page }) => {
  test.skip(!REAL, "auto_fix_e2e.rs runs this one");
  await dialRealOrchestrator(page, REAL!);
  await page.setViewportSize(WIDE);
  await page.goto("/");
  const shown = page.locator('[data-testid^="question-"][role="group"]');
  await expect(shown).toContainText("Fix the login");
  await shown.getByRole("button", { name: "Answer Go on" }).click();
  await expect(shown).toHaveCount(0);
});
