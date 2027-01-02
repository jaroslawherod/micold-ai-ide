// #2814 US1, US2, US5, US6 (T010): what a coordinator's board shows and offers, against the fake
// backend that `packages/protocol/tests/mockBoardContract.test.ts` holds to the orchestrator's
// answers: every column with `n/limit`, a full one in words, paused items as a second number, marks,
// the moves of TODO by keyboard, the plan, a phone, a viewer, a second window, limits from Settings.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { BOARD_PROJECT, boardColumn, boardTask, createCoordinator, enterTaskAction, menuHasFocus, openAllSessions, openDeskPart, openSettings, provisionMock, pushChange, seedBoard, signInToDesk, taskAction } from "./helpers";

/** Signs in and creates the coordinator; `kanban` opens its Kanban tab (the page opens on Chat, #2890). */
async function open(page: Page, kanban = true): Promise<void> {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signInToDesk(page);
  await createCoordinator(page, "board-c");
  if (kanban) await page.getByTestId("coordinator-tab-kanban").click();
}

const count = (page: Page, phase: string) => page.getByTestId(`${boardColumn(phase)}-count`);
const todo = (page: Page) => page.getByTestId(boardColumn("todo")).locator('[data-testid^="task-title-"]').allTextContents();

test("every phase is a column with its count, limit and marks; every item names what it waits for", async ({ page }) => {
  await open(page);
  await expect(page.getByTestId(`board-${BOARD_PROJECT}-empty`)).toBeVisible();
  await seedBoard(page);
  await expect(count(page, "todo")).toHaveText("3");
  await expect(count(page, "plan")).toHaveText("2/3");
  await expect(count(page, "implement")).toHaveText("5/1");
  await expect(page.getByTestId(`${boardColumn("implement")}-mark`)).toContainText("Over the limit");
  await expect(count(page, "ci")).toHaveText("6/6");
  await expect(page.getByTestId(`${boardColumn("ci")}-mark`)).toContainText("Full");
  await expect(page.getByTestId(`${boardColumn("ci")}-paused`)).toHaveText("1 paused");
  await expect(count(page, "review_ship")).toHaveText("8/10");
  await expect(page.getByTestId("task-wait-p1")).toContainText("Paused: waits for a free place in Implement");
  await expect(page.getByTestId("task-wait-p8")).toContainText("Waits for: task p4, which is on hold");
  await expect(page.getByTestId("task-wait-q0")).toContainText("Waits for the owner's approval");
  await expect(page.getByTestId("task-wait-q1")).toContainText("Waits for a review on GitHub");
  await expect(page.getByTestId("task-wait-q2")).toContainText("A rule on GitHub holds the merge");
  await expect(page.getByTestId("task-wait-q3")).toContainText("GitHub refused the merge");
  await expect(page.getByTestId("task-wait-q4")).toContainText("The pull request is still a draft");
  await expect(page.getByTestId("task-block-p2-question")).toContainText("Blocked: its worker waits for an answer");
  await expect(page.getByTestId("task-fast-path-p3")).toBeVisible();
  await expect(page.getByTestId("task-issue-p3")).toHaveText("Issue a #7");
  // The endings are folded away in Done until asked for.
  await expect(page.getByTestId("task-e1")).toHaveCount(0);
  await page.getByRole("button", { name: "Show Done" }).click();
  await expect(page.getByTestId("task-ending-e1")).toHaveText("Failed");
  await expect(page.getByTestId("task-ending-e2")).toHaveText("Rejected");
});

test("an item moves from column to column by the feed, in every window", async ({ page, context }) => {
  const other = await context.newPage();
  for (const window of [page, other]) {
    await open(window);
    await pushChange(window, boardTask("a", "implement", 0));
    await expect(page.getByTestId(boardColumn("implement")).getByTestId("task-a")).toBeVisible();
  }
  for (const window of [page, other]) {
    await pushChange(window, boardTask("a", "ci", 0, { waiting: { cause: "checks" } }));
    await expect(window.getByTestId(boardColumn("ci")).getByTestId("task-a")).toContainText("Waits for the checks");
    await expect(count(window, "implement")).toHaveText("0/2");
  }
});

test("a finished item of a removed coordinator says so; a live or the built-in one reads as before (#3031)", async ({ page }) => {
  await open(page, false);
  await createCoordinator(page, "gone");
  await pushChange(page, boardTask("old", "done", 0, { coordinator: "coord-2" }));
  await pushChange(page, boardTask("builtin", "plan", 0, { coordinator: "implicit" }));
  await page.getByTestId("coordinator-row-board-c").click();
  await page.getByTestId("coordinator-tab-kanban").click();
  await page.getByRole("button", { name: "Show Done" }).click();
  await expect(page.getByTestId("task-coordinator-old")).toHaveText("Coordinator: gone");
  await expect(page.getByTestId("task-coordinator-builtin")).toHaveText("Coordinator: another one");
  await page.getByTestId("coordinator-row-gone").click();
  await page.getByTestId("desk-menu").click();
  await page.getByTestId("coordinator-remove").click();
  await page.getByTestId("coordinator-remove-dialog-confirm").click();
  await expect(page.getByTestId("coordinator-row-gone")).toHaveCount(0);
  await expect(page.getByTestId("coordinator-name")).toContainText("board-c");
  await page.getByTestId("coordinator-tab-kanban").click();
  const showDone = page.getByRole("button", { name: "Show Done" });
  if (await showDone.isVisible()) await showDone.click();
  await expect(page.getByTestId("task-coordinator-old")).toHaveText("Coordinator: removed");
  await expect(page.getByTestId("task-coordinator-builtin")).toHaveText("Coordinator: another one");
});

test("the user reorders and cancels in TODO with the keyboard alone; nothing starts", async ({ page }) => {
  await open(page);
  for (const [at, id] of ["a", "b", "c"].entries()) await pushChange(page, boardTask(id, "todo", at));
  await expect.poll(() => todo(page)).toEqual(["task a", "task b", "task c"]);
  await expect(await taskAction(page, "a", "up")).toBeDisabled();
  await page.keyboard.press("Escape");
  await enterTaskAction(page, "a", "down");
  await expect.poll(() => todo(page)).toEqual(["task b", "task a", "task c"]);
  await enterTaskAction(page, "c", "cancel");
  await expect.poll(() => todo(page)).toEqual(["task b", "task a"]);
  await expect(count(page, "done")).toHaveText("1");
  await expect(count(page, "plan")).toHaveText("0/3");
});

test("a start refused for the project's access says what is missing and where to set it (#2816)", async ({ page, context }) => {
  await open(page);
  const missing = [{ item: "token", repository: "app", reason: "cannot_push", names: ["org"] }, { item: "author" }];
  await pushChange(page, boardTask("a", "todo", 0, { start_refusal: { project: "app", missing } }));
  const refusal = page.getByTestId("task-refusal-a");
  await expect(refusal).toContainText("Not started");
  await expect(refusal).toContainText("app: the GitHub token org cannot push to it.");
  await expect(refusal).toContainText("No Git author");
  const result = await new AxeBuilder({ page }).include('[data-testid="task-refusal-a"]').withRules(["color-contrast", "link-name"]).analyze();
  expect(result.violations.map((v) => v.id)).toEqual([]);
  // The guide opens beside the board; its page is not needed here.
  await context.route("https://jaroslawherod.github.io/**", (route) => route.fulfill({ body: "guide" }));
  const guide = context.waitForEvent("page");
  await refusal.getByRole("link", { name: "Set the Git author of a daemon" }).focus();
  await page.keyboard.press("Enter");
  expect((await guide).url()).toContain("#git-author-of-a-session");
  await refusal.getByRole("link", { name: "Open the project's settings" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("settings-body-projects")).toBeVisible();
  await page.goBack();
  // The next start goes through: the item moves on and the reason is gone.
  await pushChange(page, boardTask("a", "plan", 0));
  await expect(page.getByTestId("task-a")).toBeVisible();
  await expect(page.getByTestId("task-refusal-a")).toHaveCount(0);
});

test("a dead worker is restarted from its card, by pointer and by keyboard, on a desktop and a phone (#2904)", async ({ page }) => {
  await open(page);
  const worker = { unit: "u1", coordinator: "coord-1", project: BOARD_PROJECT, session: "s1", state: "stopped", last_activity: 1, prs: [], ready_to_close: false, workspace: [] };
  await pushChange(page, { kind: "upsert", entity: { type: "child", value: worker } });
  const dies = (unit = "u1") => pushChange(page, boardTask("a", "implement", 0, { unit, holds_slot: false, slot_released: true, blocks: [{ cause: "worker_stopped" }] }));
  // The mark goes with the look that finds the session running, which the feed tells.
  const comesBack = async () => {
    await expect(page.getByTestId("task-restarting-a")).toHaveCount(0);
    await expect(page.getByTestId("task-restart-failure-a")).toHaveCount(0);
    await pushChange(page, boardTask("a", "implement", 0, { unit: "u1" }));
    await expect(page.getByTestId("task-block-a-worker_stopped")).toHaveCount(0);
    await expect(page.getByTestId("task-released-a")).toHaveCount(0);
    await (await taskAction(page, "a", "hold")).waitFor();
    await expect(page.getByTestId("task-restart-a")).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("task-hold-a")).toHaveCount(0);
  };
  for (const viewport of [{ width: 1280, height: 900 }, { width: 390, height: 844 }]) {
    await page.setViewportSize(viewport);
    await dies();
    if (viewport.width < 600) {
      // A phone has no tabs: the narrowed desk shows the chat until its board view is opened.
      await openDeskPart(page, "kanban");
      await page.getByTestId(`board-${BOARD_PROJECT}-show-implement`).click();
    }
    await expect(page.getByTestId("task-released-a")).toContainText("Holds no place");
    await expect(page.getByTestId(`${boardColumn("implement")}-released`)).toHaveText("1 without a place");
    const card = await new AxeBuilder({ page }).include('[data-testid="task-a"]').withRules(["color-contrast"]).analyze();
    expect(card.violations.map((v) => v.id)).toEqual([]);
    for (const press of [async () => (await taskAction(page, "a", "restart")).click(), () => enterTaskAction(page, "a", "restart")]) {
      // Refused for a worker that is not there: only a next restart that goes through takes the reason away.
      await dies("gone");
      await press();
      await expect(page.getByTestId("task-restart-failure-a")).toBeVisible();
      await dies();
      await press();
      await comesBack();
    }
  }
});

test("on a phone one column shows at a time, behind a selector with the counts", async ({ page }) => {
  await open(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await seedBoard(page);
  await expect(page.getByTestId(boardColumn("todo"))).toBeVisible();
  await expect(page.getByTestId(boardColumn("ci"))).toHaveCount(0);
  await page.getByRole("radio", { name: "CI 6/6" }).click();
  await expect(page.getByTestId("task-p4")).toBeVisible();
  await expect(page.getByTestId(boardColumn("todo"))).toHaveCount(0);
  // Nothing sticks out of a phone.
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true);
  const box = (await page.getByTestId(boardColumn("ci")).boundingBox())!;
  expect(box.x + box.width).toBeLessThanOrEqual(390);
});

test("a viewer sees the board and no action", async ({ page }) => {
  await open(page);
  await seedBoard(page);
  await expect(await taskAction(page, "t1", "cancel")).toBeVisible();
  await page.keyboard.press("Escape");
  await provisionMock(page, "setRole", "viewer");
  await expect(page.getByTestId("task-t1")).toBeVisible();
  // A viewer's menu has what only reads (#3141), and nothing that changes.
  await expect(await taskAction(page, "t1", "tokens")).toBeVisible();
  const offered = await page.getByRole("menuitem").evaluateAll((items) => items.map((i) => i.getAttribute("data-testid")));
  const reads = ["task-plan-t1", "task-open-t1", "task-tokens-t1", "task-settings-t1"];
  expect(offered.filter((id) => !reads.includes(id!))).toEqual([]);
  expect(offered).toContain("task-tokens-t1");
});

test("a limit set in Settings holds on the board, and the default comes back", async ({ page }) => {
  await open(page);
  await pushChange(page, boardTask("a", "implement", 0));
  await pushChange(page, boardTask("b", "implement", 1));
  await openSettings(page, "projects");
  const field = page.getByTestId(`kanban-implement-${BOARD_PROJECT}`);
  await field.fill("0");
  await expect(page.getByTestId(`kanban-save-${BOARD_PROJECT}`)).toBeDisabled();
  await field.fill("1");
  await page.getByTestId(`kanban-save-${BOARD_PROJECT}`).click();
  await expect(page.getByTestId(`kanban-saved-${BOARD_PROJECT}`)).toBeVisible();
  const result = await new AxeBuilder({ page })
    .include(`[data-testid="project-group-kanban-${BOARD_PROJECT}"]`)
    .withRules(["color-contrast", "button-name", "label", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value", "aria-valid-attr"])
    .analyze();
  expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
  await page.goBack();
  await page.getByTestId("coordinator-row-board-c").click();
  await expect(count(page, "implement")).toHaveText("2/1");
  await expect(page.getByTestId(`${boardColumn("implement")}-mark`)).toContainText("Over the limit");
});

test("Chat and Board are tabs from 600 px, and the desk keeps the one chosen (#2890)", async ({ page }) => {
  await open(page, false);
  await expect(page.getByTestId("coordinator-chat")).toBeVisible();
  await expect(page.getByTestId("coordinator-board")).toHaveCount(0);
  await page.getByTestId("coordinator-tab-kanban").click();
  await expect(page.getByTestId("coordinator-board")).toBeVisible();
  await expect(page.getByTestId("coordinator-chat")).toHaveCount(0);
  await openAllSessions(page);
  await page.getByTestId("coordinators-destination").click();
  await expect(page.getByTestId("coordinator-board")).toBeVisible();
});

test("the columns share the whole width, and scroll below their smallest one (3069 FR-204, SC-202)", async ({ page }) => {
  await open(page);
  await seedBoard(page);
  await page.setViewportSize({ width: 1920, height: 1000 });
  const phases = ["todo", "plan", "implement", "ci", "review_ship", "handoff", "done"];
  const boxes = async () => Promise.all(phases.map(async (p) => (await page.getByTestId(boardColumn(p)).boundingBox())!));
  const pane = (await page.getByTestId("content-pane").boundingBox())!;
  const wide = await boxes();
  for (const box of wide) expect(Math.abs(box.width - wide[0]!.width)).toBeLessThanOrEqual(1);
  // Only the pane's own padding is left on each side of the seven.
  expect(wide[0]!.x - pane.x).toBeLessThanOrEqual(20);
  const spare = pane.x + pane.width - (wide[6]!.x + wide[6]!.width);
  expect(spare).toBeGreaterThanOrEqual(0);
  expect(spare).toBeLessThanOrEqual(20);
  const scroller = page.getByTestId(`board-${BOARD_PROJECT}-columns`);
  const scrolls = () => scroller.evaluate((el) => el.scrollWidth > el.clientWidth);
  expect(await scrolls()).toBe(false);
  // A narrow window: none is under its smallest width, and the row scrolls.
  await page.setViewportSize({ width: 1000, height: 900 });
  for (const box of await boxes()) expect(box.width).toBeGreaterThanOrEqual(199);
  expect(await scrolls()).toBe(true);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true);
});

for (const [name, width] of [["wide", 1280], ["phone", 390]] as const) {
  test(`a task's name opens its worker by keyboard and Back returns to the board, ${name}`, async ({ page }) => {
    await open(page);
    await page.setViewportSize({ width, height: 844 });
    await openDeskPart(page, "kanban");
    await pushChange(page, { kind: "upsert", entity: { type: "child", value: { unit: "u1", coordinator: "coord-1", session: "u1-s", project: BOARD_PROJECT, workspace: ["app"], state: "working", last_activity: 1_700_000_000, prs: [], ready_to_close: false } } });
    await pushChange(page, boardTask("a", "todo", 0));
    await pushChange(page, boardTask("b", "todo", 1, { unit: "u1" }));
    await expect(page.getByRole("link", { name: "task a" })).toHaveCount(0);
    const link = page.getByRole("link", { name: "task b" });
    if (width < 600) expect((await link.boundingBox())!.height).toBeGreaterThanOrEqual(40);
    const result = await new AxeBuilder({ page }).include('[data-testid="task-b"]').withRules(["color-contrast", "link-name"]).analyze();
    expect(result.violations.map((v) => v.id)).toEqual([]);
    if (process.env.BOARD_SHOTS) await page.screenshot({ path: `${process.env.BOARD_SHOTS}/board-${name}.png` });
    await link.focus();
    await page.keyboard.press("Enter");
    await expect(page.getByTestId("child-transcript")).toBeVisible();
    await page.goBack();
    await expect(page.getByTestId("child-transcript")).toHaveCount(0);
    await expect(link).toBeVisible();
  });
}

test("a long on-hold reason stays inside its card", async ({ page }) => {
  await open(page);
  const long = `Rename ${"every_caller_of_the_old_name_".repeat(4)} and then update the guide and the changelog`;
  await pushChange(page, boardTask("b", "todo", 0, { title: long, holds_slot: false }));
  await pushChange(page, boardTask("c", "plan", 0, { hold: { by: { kind: "coordinator" }, since: 1_700_000_000, for_task: "b", stopping: false }, holds_slot: false }));
  // The narrowest columns the board draws.
  for (const width of [1000, 390]) {
    await page.setViewportSize({ width, height: 900 });
    if (width < 600) {
      await openDeskPart(page, "kanban");
      await page.getByRole("radio", { name: /^Plan/ }).click();
    }
    const card = (await page.getByTestId("task-c").boundingBox())!;
    const line = (await page.getByTestId("task-hold-mark-c").boundingBox())!;
    expect(line.x).toBeGreaterThanOrEqual(card.x);
    expect(line.x + line.width).toBeLessThanOrEqual(card.x + card.width);
    expect(await page.getByTestId("task-c").evaluate((n) => n.scrollWidth <= n.clientWidth)).toBe(true);
  }
});

test("opening and closing a menu never widens a phone's page (#3439)", async ({ page }) => {
  await open(page);
  await pushChange(page, boardTask("a", "todo", 0));
  await page.setViewportSize({ width: 390, height: 844 });
  // The widest the page is in any frame from here on.
  await page.evaluate(() => {
    const w = globalThis as unknown as { __widest: number };
    const frame = () => {
      w.__widest = Math.max(w.__widest, document.documentElement.scrollWidth);
      requestAnimationFrame(frame);
    };
    w.__widest = 0;
    frame();
  });
  const widest = () => page.evaluate(() => (globalThis as unknown as { __widest: number }).__widest);
  for (const button of ["desk-menu", "task-menu-a"]) {
    if (button === "task-menu-a") await openDeskPart(page, "kanban");
    await page.getByTestId(button).click();
    const item = page.getByRole("menuitem").first();
    await expect(item).toBeVisible();
    await menuHasFocus(item);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menuitem")).toHaveCount(0);
    expect(await widest(), button).toBe(390);
  }
});

// #3414: a task moves while its card's menu is open.
for (const [name, width] of [["wide", 1280], ["phone", 390]] as const) {
  test(`a card's open menu stays when the task changes column, and says so, ${name}`, async ({ page }) => {
    await open(page);
    await page.setViewportSize({ width, height: 844 });
    await openDeskPart(page, "kanban");
    await pushChange(page, boardTask("a", "todo", 0));
    await page.getByTestId("task-menu-a").click();
    const cancel = page.getByTestId("task-cancel-a");
    await menuHasFocus(cancel);
    // Fully open: an entry is 40 px high once the menu has grown to its size.
    await expect.poll(async () => (await cancel.boundingBox())!.height).toBe(40);
    await expect.poll(async () => (await cancel.boundingBox())!.width).toBeGreaterThanOrEqual(112);
    const at = (await cancel.boundingBox())!;
    await pushChange(page, boardTask("a", "implement", 0, { title: "task a" }));
    await expect(page.getByTestId("task-menu-a-note")).toContainText("The card moved to Implement");
    // No longer offered: disabled, in its place.
    await expect(cancel).toBeDisabled();
    // The menu keeps its size and place: the note wraps to its width.
    expect(await cancel.boundingBox()).toEqual(at);
    const menu = (await page.getByTestId("task-menu-a-note").boundingBox())!;
    expect(menu.x + menu.width).toBeLessThanOrEqual(width);
    // A phone draws the shown column alone.
    if (width >= 600) await expect(count(page, "implement")).toHaveText("1/2");
    // An entry that still holds does what it says, and the card then moves.
    await page.getByTestId("task-hold-a").click();
    await expect(page.getByTestId("task-hold-a")).toHaveCount(0);
    if (width < 600) await page.getByRole("radio", { name: /^Implement/ }).click();
    await expect(page.getByTestId(boardColumn("implement")).getByTestId("task-a")).toBeVisible();
  });
}
