// #3061 US2 (T024): the card of a task says how far its flow is and which reports were refused, and the dialog Steps
// has every step with its result, commit and reason, wide and on a phone, against the mock. The last case is the same
// against a real orchestrator, daemon and flow program.
import { appendFileSync } from "node:fs";
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { boardPr, boardTask, createCoordinator, dialRealOrchestrator, openDeskPart, provisionMock, pushChange, REAL, signInToDesk, startInLocale, taskAction } from "./helpers";

const SIZES = [
  ["wide", { width: 1280, height: 900 }],
  ["phone", { width: 390, height: 844 }],
] as const;
const NEW = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d";
const OLD = "9f8e7d6c5b4a39281706f5e4d3c2b1a09f8e7d6c";
/** Longer than a phone is wide, without a space. */
const LONG = "licences-of-all-that-we-ship".repeat(4);
const MARKUP = "<img src=x onerror=alert(1)> **bold**";
const AT = Date.UTC(2026, 11, 30, 14, 2);

type Row = Record<string, unknown>;
const of = (commit: string, repository = "app") => ({ repository, commit });
const step = (id: string, name: string, kind: string, more: Row = {}): Row => ({ id, name, kind: "command", part: "default", state: { kind }, at: null, attempts: 0, code: null, value: null, reason: null, cut: false, commits: [], clean: true, ...more });
const action = (name: string, column: string, steps: Row[], state: Row = { kind: "runs" }): Row => ({ action: name, column, state, steps });
const leftOut = (name: string, column: string, why: string) => action(name, column, [step(`${name}/1`, name, "left_out", { state: { kind: "left_out", why } })], { kind: "left_out", why });

const EVERY = [
  leftOut("write-plan", "plan", "fast_path"),
  action("build", "implement", [step("build/1", "build", "under_way")]),
  action("check", "implement", [
    step("check/1", "test", "passed", { at: AT, attempts: 2, commits: [of(NEW)] }),
    step("check/2", "licences", "did_not_apply", { code: "paths", value: "docs/**", reason: "no changed file matches docs/**", commits: [of(NEW)] }),
    step("check/3", "types", "did_not_apply", { code: "replaced", value: "check/1", reason: "check/1 takes its place" }),
    step("check/4", "lint", "failed", { attempts: 1, code: "exit", value: "3", reason: "it ended with 3", commits: [of(NEW)], clean: false }),
    step("check/5", "slow", "failed", { attempts: 1, code: "time_limit", value: "1", reason: "it took longer" }),
    step("check/6", "killed", "failed", { attempts: 1, code: "could_not_run", value: "-9", reason: "signal 9" }),
  ]),
  action("review", "implement", [
    step("review/1", "review", "passed", { at: AT, commits: [of(OLD)] }),
    step("review/2", "second look", "stopped", { attempts: 3, reason: `${MARKUP} ${"why ".repeat(8)}`, cut: true }),
  ]),
  action("announce", "implement", [], { kind: "skipped", reason: `Reviews happen on GitHub. ${MARKUP}` }),
  action("choose-flow", "implement", [], { kind: "nothing_to_do" }),
  leftOut("on-red", "implement", "red"),
  leftOut("on-changes", "implement", "changes"),
  leftOut("on-conflict", "implement", "conflict"),
  action("hand-off", "done", [step("hand-off/1", LONG, "not_reached")]),
];
const HEAD: Row = { known: true, version: "1.1", standing: { action: "build", step: "build/1", name: "build", stopped: false }, passed: 2, total: 11 };

const card = (page: Page) => page.getByTestId("task-a");
const line = (page: Page) => page.getByTestId("task-steps-line-a");
const refused = (page: Page) => page.locator('[data-testid^="task-refused-a-"]');
const dialog = (page: Page) => page.getByTestId("task-steps-dialog");
const stepRow = (page: Page, id: string) => dialog(page).getByTestId(`task-step-${id}`);
const actionRow = (page: Page, name: string) => dialog(page).getByTestId(`task-action-${name}`);

async function board(page: Page, size: { width: number; height: number } = SIZES[0][1]): Promise<void> {
  await page.setViewportSize(size);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signInToDesk(page);
  await createCoordinator(page, "steps-c");
  await openDeskPart(page, "kanban");
}

/** On a phone the column of the task. */
async function toImplement(page: Page): Promise<void> {
  const column = page.getByRole("radio", { name: /^Implement/ });
  if (await column.count()) await column.click();
}

/** Tells the mock the whole list. */
async function tell(page: Page, version: string, actions: Row[]): Promise<void> {
  await page.evaluate((steps) => (globalThis as unknown as { __micoldMock: { setTaskSteps(t: string, s: unknown): void } }).__micoldMock.setTaskSteps("a", steps), { version, steps: { standing: null, actions } });
}

const show = (page: Page, steps: Row | undefined, more: Row = {}, phase = "implement") => pushChange(page, boardTask("a", phase, 0, { unit: "u-a", ...(steps ? { steps } : {}), ...more }));

async function openSteps(page: Page): Promise<void> {
  await (await taskAction(page, "a", "steps")).click();
  await expect(dialog(page)).toBeVisible();
}

/** Nothing in `box` is cut or outside it. */
async function whole(box: Locator): Promise<void> {
  const over = await box.evaluate((root) => {
    const right = root.getBoundingClientRect().right;
    const all = Array.from(root.querySelectorAll<HTMLElement>("*"));
    return all.filter((n) => Array.from(n.getClientRects()).some((r) => r.right > right + 0.5) || (n.clientWidth > 0 && n.scrollWidth > n.clientWidth + 1)).map((n) => n.textContent);
  });
  expect(over).toEqual([]);
}

async function readable(page: Page, testId: string): Promise<void> {
  const result = await new AxeBuilder({ page }).include(`[data-testid="${testId}"]`).analyze();
  expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(" ")}`)).toEqual([]);
}

test("the card says where the flow stands, in each case", async ({ page }) => {
  await board(page);
  await show(page, HEAD);
  await expect(line(page)).toContainText("Step: build, build — under way");
  await show(page, { known: true, version: "1.2", standing: null, passed: 5, total: 11 });
  await expect(line(page)).toContainText("Steps: 5 of 11 passed");
  const stopped = { action: "review", step: "review/2", name: "second look", stopped: true };
  await show(page, { known: true, version: "1.3", standing: { ...stopped, code: "changes", reason: "the reviewer asks for changes" }, passed: 5, total: 11 });
  await expect(line(page)).toContainText("Stopped at review, second look: the coordinator is asked");
  await expect(line(page)).toContainText("The reviewer asks for changes.");
  await show(page, { known: true, version: "1.4", standing: { ...stopped, reason: MARKUP, cut: true }, passed: 5, total: 11 });
  await expect(line(page)).toContainText(`${MARKUP}… (shortened)`);
  await show(page, { known: false });
  await expect(line(page)).toContainText("Steps not known");

  // One that never started has no steps, and no way to them.
  await show(page, undefined, {}, "todo");
  await expect(line(page)).toHaveCount(0);
  await page.getByTestId("task-menu-a").click();
  await expect(page.getByRole("menuitem").first()).toBeVisible();
  await expect(page.getByTestId("task-steps-a")).toHaveCount(0);
});

for (const [name, size] of SIZES) {
  test(`${name}: a refused report names its pull request, the commit and each missing step on the card`, async ({ page }) => {
    await board(page, size);
    const missing = (id: string, name: string, known: Row) => ({ action: id.split("/")[0], id, name, known });
    const report = {
      repository: "shop",
      number: 5,
      commit: NEW,
      missing: [
        missing("check/1", "test", { kind: "other_commit", result: "passed", commit: OLD }),
        missing("check/2", LONG, { kind: "uncommitted", result: "did_not_apply" }),
        missing("review/1", "review", { kind: "never_ran" }),
        missing("review/2", "second", { kind: "failed", reason: MARKUP, cut: true, commit: null }),
        missing("review/3", "third", { kind: "under_way" }),
        missing("review/4", "fourth", { kind: "stopped", code: "time_limit", value: "5", reason: "it took longer", cut: false, commit: NEW }),
      ],
    };
    await show(page, HEAD, { refused_reports: [report, { ...report, repository: "docs", number: 7, missing: [report.missing[2]] }] });
    const shown = page.getByTestId("task-refused-a-shop#5");
    await toImplement(page);
    for (const text of [
      "Not accepted: shop#5",
      "for commit 1a2b3c4",
      "check · test: passed for another commit, 9f8e7d6",
      `check · ${LONG}: did not apply with uncommitted files`,
      "review · review: never ran",
      `review · second: failed: ${MARKUP}… (shortened)`,
      "review · third: is under way",
      "review · fourth: stopped: It took longer than its limit of 5 minutes.",
      "The worker runs these steps and reports again.",
    ])
      await expect(shown).toContainText(text);
    await expect(page.getByTestId("task-refused-a-docs#7")).toContainText("Not accepted: docs#7");
    await whole(card(page));
    await readable(page, "task-a");
    // The task is in CI with another pull request.
    await show(page, HEAD, { refused_reports: [report] }, "ci");
    if (name === "phone") await page.getByRole("radio", { name: /^CI / }).click();
    await expect(shown).toContainText("The task goes on with its accepted pull requests.");
    await expect(page.getByTestId("task-refused-a-docs#7")).toHaveCount(0);
    await show(page, HEAD, {}, "ci");
    await expect(refused(page)).toHaveCount(0);
  });

  for (const scheme of ["light", "dark"] as const) {
    test(`${name}, ${scheme}: every step has its state in words, its commit and its reason`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await board(page, size);
      await pushChange(page, boardPr(7, "u-a", OLD));
      await pushChange(page, boardPr(9, "u-a", NEW));
      await tell(page, "1.1", EVERY);
      await show(page, HEAD);
      await toImplement(page);
      await openSteps(page);
      const shown = dialog(page);
      await expect(shown).toContainText("Steps of “task a”");
      expect(await shown.getByRole("heading", { level: 2 }).allTextContents()).toEqual(["Plan", "Implement", "Done"]);
      expect(await shown.getByRole("heading", { level: 3 }).allTextContents()).toEqual(EVERY.map((a) => a.action));

      await expect(actionRow(page, "write-plan")).toContainText("The task is on the fast path.");
      await expect(stepRow(page, "write-plan/1")).toContainText("left out");
      await expect(stepRow(page, "build/1")).toContainText("under way");
      const passed = stepRow(page, "check/1");
      await expect(passed).toContainText("passed");
      await expect(passed).toContainText("commit 1a2b3c4");
      await expect(passed).toContainText("2 of 3 attempts used");
      await expect(passed).not.toContainText(/fail|older/);
      await expect(stepRow(page, "check/2")).toContainText("did not apply");
      await expect(stepRow(page, "check/2")).toContainText("No changed file matches docs/**.");
      await expect(stepRow(page, "check/3")).toContainText("The step test took its place.");
      const failed = stepRow(page, "check/4");
      await expect(failed).toContainText("failed");
      await expect(failed).toContainText("Its command ended with code 3.");
      await expect(failed).toContainText("with uncommitted files");
      await expect(stepRow(page, "check/5")).toContainText("It took longer than its limit of 1 minute.");
      await expect(stepRow(page, "check/6")).toContainText("signal 9 ended it");
      await expect(stepRow(page, "review/1")).toContainText("for an older commit");
      await expect(stepRow(page, "review/1")).not.toContainText("attempts");
      const stopped = stepRow(page, "review/2");
      await expect(stopped).toContainText("stopped");
      await expect(stopped).toContainText(MARKUP);
      await expect(stopped).toContainText("… (shortened)");
      await expect(actionRow(page, "announce")).toContainText("skipped");
      await expect(actionRow(page, "announce")).toContainText(`Skipped in the project's flow files: Reviews happen on GitHub. ${MARKUP}`);
      await expect(actionRow(page, "choose-flow")).toContainText("This action has no steps.");
      for (const [back, why] of [["red", "its checks failed"], ["changes", "changes were asked for"], ["conflict", "a merge conflict"]]) await expect(actionRow(page, `on-${back}`)).toContainText(why!);
      await expect(stepRow(page, "hand-off/1")).toContainText(LONG);
      await expect(stepRow(page, "hand-off/1")).toContainText("not reached");
      // An icon beside each word, and no text of a project or a worker became markup.
      for (const id of ["write-plan/1", "build/1", "check/1", "check/2", "check/4", "review/2", "hand-off/1"]) await expect(stepRow(page, id)).toContainText(/\p{Co}/u);
      await expect(shown.locator("img, strong")).toHaveCount(0);

      await whole(page.getByTestId("task-steps-list"));
      const box = (await shown.boundingBox())!;
      expect(box.y).toBeGreaterThanOrEqual(0);
      expect(box.y + box.height).toBeLessThanOrEqual(size.height);
      await readable(page, "task-steps-dialog");
      // The keyboard can scroll it to its end, and Escape closes it.
      await page.getByTestId("task-steps-list").focus();
      await page.keyboard.press("End");
      await expect(stepRow(page, "hand-off/1")).toBeInViewport();
      await page.keyboard.press("Escape");
      await expect(shown).toHaveCount(0);
    });
  }
}

test("the open dialog follows the task, and each repository has its own newest commit", async ({ page }) => {
  await board(page);
  await pushChange(page, boardPr(7, "u-a", NEW));
  const both = (state: string) => [action("check", "implement", [step("check/1", "test", state, { commits: [of(NEW), of(OLD, "docs")] })])];
  await tell(page, "1.1", both("failed"));
  await show(page, HEAD);
  await openSteps(page);
  const test1 = stepRow(page, "check/1");
  await expect(test1).toContainText("failed");
  await expect(test1).toContainText("app commit 1a2b3c4 · docs commit 9f8e7d6");
  await expect(test1).not.toContainText("older");
  await tell(page, "1.2", both("passed"));
  await show(page, { ...HEAD, version: "1.2" });
  await expect(test1).toContainText("passed");
  // A push: the result is not for the commit that the pull request has now.
  await pushChange(page, boardPr(7, "u-a", OLD));
  await expect(test1).toContainText("for an older commit");
  // It stays open when the task moves to another column.
  await show(page, { ...HEAD, version: "1.2" }, {}, "ci");
  await expect(card(page)).toBeVisible();
  await expect(test1).toContainText("passed");
});

test("a Done task keeps its steps, those of the hand-off included, for a viewer too", async ({ page }) => {
  await board(page);
  await tell(page, "1.9", [action("hand-off", "done", [step("hand-off/1", "hand-off", "passed", { at: AT })])]);
  await provisionMock(page, "setRole", "viewer");
  await show(page, { known: true, version: "1.9", standing: null, passed: 1, total: 1 }, {}, "done");
  await page.getByRole("button", { name: "Show Done" }).click();
  await expect(card(page)).toBeVisible();
  await expect(line(page)).toHaveCount(0);
  await openSteps(page);
  await expect(stepRow(page, "hand-off/1")).toContainText("passed");
});

test("steps that are read, unread and unknown say so", async ({ page }) => {
  await board(page);
  // The mock knows no steps of this task yet: the read fails.
  await show(page, HEAD);
  await openSteps(page);
  const failed = page.getByTestId("task-steps-failed");
  await expect(failed).toContainText("The steps could not be read.");
  await readable(page, "task-steps-dialog");
  await page.evaluate(() => {
    const world = globalThis as unknown as { __micoldMock: { setTaskSteps(t: string, s: unknown): void }; __answer(s: unknown): void };
    world.__micoldMock.setTaskSteps("a", new Promise((answer) => (world.__answer = answer)));
  });
  await show(page, { ...HEAD, version: "1.0" });
  await page.keyboard.press("Escape");
  await expect(dialog(page)).toHaveCount(0);
  await page.evaluate((steps) => (globalThis as unknown as { __answer(s: unknown): void }).__answer(steps), { version: "1.0", steps: { standing: null, actions: EVERY } });
  await openSteps(page);
  await expect(stepRow(page, "check/1")).toBeVisible();
  await expect(failed).toHaveCount(0);

  await show(page, { known: false });
  await expect(page.getByTestId("task-steps-unknown")).toContainText("Steps not known");
  await expect(stepRow(page, "check/1")).toHaveCount(0);
  await readable(page, "task-steps-dialog");
});

test("while the steps are read the dialog says so, and Try again reads them again", async ({ page }) => {
  await board(page);
  await page.evaluate(() => {
    const world = globalThis as unknown as { __micoldMock: { setTaskSteps(t: string, s: unknown): void }; __refuse(e: unknown): void };
    world.__micoldMock.setTaskSteps("a", new Promise((_, refuse) => (world.__refuse = refuse)));
  });
  await show(page, HEAD);
  await openSteps(page);
  await expect(page.getByTestId("task-steps-loading")).toBeVisible();
  await page.evaluate(() => (globalThis as unknown as { __refuse(e: unknown): void }).__refuse(new Error("gone")));
  await expect(page.getByTestId("task-steps-failed")).toBeVisible();
  await expect(page.getByTestId("task-steps-loading")).toHaveCount(0);
  await tell(page, "1.1", EVERY);
  await page.getByRole("button", { name: "Try again" }).click();
  await expect(stepRow(page, "check/1")).toBeVisible();
  await expect(page.getByTestId("task-steps-failed")).toHaveCount(0);
});

test("in Polish the card and the dialog have no English words of ours", async ({ page }) => {
  await startInLocale(page, "pl");
  await board(page, SIZES[1][1]);
  await tell(page, "1.1", EVERY);
  const missing = (id: string, known: Row) => ({ action: "review", id, name: id, known });
  const missed = [
    missing("review/1", { kind: "never_ran" }),
    missing("review/2", { kind: "failed", code: "changes", reason: "the reviewer asks for changes", cut: false, commit: NEW }),
    missing("review/3", { kind: "stopped", code: "exit", value: "3", reason: "it ended with 3", cut: false, commit: NEW }),
  ];
  await show(page, HEAD, { refused_reports: [{ repository: "shop", number: 5, commit: NEW, missing: missed }] });
  await toImplement(page);
  await expect(refused(page)).toContainText("Nie przyjęto: shop#5");
  await expect(refused(page)).toContainText("review · review/1: nie był uruchomiony");
  await expect(refused(page)).toContainText("review · review/2: nie powiódł się: Przeglądający prosi o zmiany.");
  await expect(refused(page)).toContainText("review · review/3: zatrzymany: Polecenie zakończyło się kodem 3.");
  await expect(refused(page)).not.toContainText(/reviewer|ended|failed|stopped/);
  await openSteps(page);
  await expect(dialog(page)).toContainText("Kroki zadania „task a”");
  await expect(stepRow(page, "check/1")).toContainText("wykorzystane próby: 2 z 3");
  await expect(stepRow(page, "check/5")).toContainText("1 minuta");
  await expect(dialog(page)).not.toContainText(/passed|failed|did not apply|left out|attempts|commit is/);
  await whole(page.getByTestId("task-steps-list"));
});

// `crates/micold-orchestrator/tests/orchestrator/flow_steps_e2e.rs` plays the installation and the worker, and runs this
// with `playwright.real.config.ts`: each line that this writes lets the worker go on.
test("against a real orchestrator: two windows follow the steps, and a refused report until the review passed", async ({ page }) => {
  test.skip(!REAL, "flow_steps_e2e.rs runs this one");
  test.setTimeout(120_000);
  const task = process.env.MICOLD_REAL_TASK!;
  const windows = [page, await page.context().newPage()];
  for (const one of windows) {
    await dialRealOrchestrator(one, REAL!);
    await one.setViewportSize(SIZES[0][1]);
    await one.goto("/");
    await openDeskPart(one, "kanban");
    await (await taskAction(one, task, "steps")).click();
    await expect(dialog(one)).toBeVisible();
  }
  const goOn = () => appendFileSync(process.env.MICOLD_REAL_SEEN!, "+");
  /** Every window shows it within 5 seconds, without a reload. */
  const each = async (check: (one: Page) => Promise<void>) => void (await Promise.all(windows.map(check)));
  const says = (id: string, text: string) => each((one) => expect(stepRow(one, id)).toContainText(text, { timeout: 5_000 }));
  const refusal = (one: Page) => one.getByTestId(`task-refused-${task}-a#3061`);

  await says("build/1", "not reached");
  goOn();
  await says("build/1", "under way");
  goOn();
  await says("build/1", "passed");
  await says("check/1", "passed");
  await says("check/1", "commit ");
  await says("review/1", "not reached");
  goOn();
  await each((one) => expect(refusal(one)).toContainText("review · review: never ran", { timeout: 5_000 }));
  await each(async (one) => {
    await one.keyboard.press("Escape");
    await expect(dialog(one)).toHaveCount(0);
    await expect(refusal(one)).toBeVisible();
    await expect(refusal(one)).toContainText("Not accepted: a#3061");
    await (await taskAction(one, task, "steps")).click();
    await expect(dialog(one)).toBeVisible();
  });
  goOn();
  await says("review/1", "passed");
  await each((one) => expect(refusal(one)).toHaveCount(0, { timeout: 5_000 }));
});
