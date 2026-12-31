// #3062 US1 (T015): under a preset with named flows the card of a task names its flow, and the dialog Steps says the
// flow and its review rounds above the list, or that none is chosen yet. A task of `light`, which has no named flows,
// looks as before (design/screens.md).
import { appendFileSync } from "node:fs";
import { expect, test } from "@playwright/test";
import { dialRealOrchestrator, openDeskPart, openSettings, REAL, startInLocale, taskAction } from "./helpers";
import { action, board, dialog, line, openSteps, readable, show, SIZES, step, stepRow, tell, toImplement, whole, type Row } from "./stepsBoard";

const STEPS = [
  action("build", "implement", [step("build/1", "fix", "passed")]),
  action("review", "implement", [
    step("review/1", "review", "did_not_apply", { code: "unchanged", reason: "the documents are the same" }),
  ]),
];
const HEAD: Row = { known: true, version: "1.1", standing: null, passed: 5, total: 9, flow: "bug" };
const ROUNDS = { "review/1": { clean: 1, changes: 1 }, "review-plan/1": { clean: 1, changes: 0 } };
const summary = (page: Parameters<typeof dialog>[0]) => dialog(page).getByTestId("task-steps-flow");

for (const [name, size] of SIZES) {
  test(`${name}: the card names the flow, in each case`, async ({ page }) => {
    await board(page, size);
    await show(page, HEAD);
    await toImplement(page);
    await expect(line(page)).toContainText("Flow bug: 5 of 9 steps passed");
    const at = { action: "review", step: "review/1", name: "review" };
    await show(page, { ...HEAD, version: "1.2", standing: { ...at, stopped: false } });
    await expect(line(page)).toContainText("Flow bug: step review, review, under way");
    await show(page, { ...HEAD, version: "1.3", standing: { action: "build", step: "build/1", name: "fix", stopped: true, code: "changes", reason: "the reviewer asks for changes" } });
    await expect(line(page)).toContainText("Flow bug: stopped at step fix, build");
    await expect(line(page)).toContainText("The reviewer asks for changes.");
    // A long name of a flow wraps.
    await show(page, { ...HEAD, version: "1.4", flow: "a-flow-with-a-very-long-name-".repeat(3) });
    await whole(page.getByTestId("task-a"));
    await readable(page, "task-a");
    // Before the choice, and with unknown steps, today's lines.
    await show(page, { known: true, version: "1.5", standing: null, passed: 1, total: 9 });
    await expect(line(page)).toContainText("Steps: 1 of 9 passed");
    await show(page, { known: false, flow: "bug" });
    await expect(line(page)).toContainText("Steps not known");
    await expect(line(page)).not.toContainText("Flow");
  });

  test(`${name}: the dialog says the flow, its review rounds and a step that did not apply`, async ({ page }) => {
    await board(page, size);
    await tell(page, "1.1", STEPS, { flow: "bug", flows: true, rounds: ROUNDS });
    await show(page, HEAD);
    await toImplement(page);
    await openSteps(page);
    await expect(summary(page)).toHaveText("Flow bug · 3 review rounds");
    await expect(stepRow(page, "review/1")).toContainText("did not apply");
    await expect(stepRow(page, "review/1")).toContainText("It passed before, and the documents are the same.");
    await whole(page.getByTestId("task-steps-list"));
    await readable(page, "task-steps-dialog");

    await tell(page, "1.2", STEPS, { flow: "chore", flows: true, rounds: { "review/1": { clean: 1, changes: 0 } } });
    await show(page, { ...HEAD, version: "1.2" });
    await expect(summary(page)).toHaveText("Flow chore · 1 review round");
    await tell(page, "1.3", STEPS, { flow: "chore", flows: true });
    await show(page, { ...HEAD, version: "1.3" });
    await expect(summary(page)).toHaveText("Flow chore");
    await tell(page, "1.4", STEPS, { flows: true });
    await show(page, { ...HEAD, version: "1.4" });
    await expect(summary(page)).toHaveText("No flow is chosen yet. Its steps follow.");
  });
}

test("a task of a preset without named flows looks as before", async ({ page }) => {
  await board(page);
  await tell(page, "1.1", STEPS);
  await show(page, { known: true, version: "1.1", standing: null, passed: 2, total: 2 });
  await expect(line(page)).toContainText("Steps: 2 of 2 passed");
  await openSteps(page);
  await expect(stepRow(page, "build/1")).toBeVisible();
  await expect(summary(page)).toHaveCount(0);
});

test("in Polish the card and the dialog name the flow", async ({ page }) => {
  await startInLocale(page, "pl");
  await board(page, SIZES[1][1]);
  await tell(page, "1.1", STEPS, { flow: "bug", flows: true, rounds: ROUNDS });
  await show(page, HEAD);
  await toImplement(page);
  await expect(line(page)).toContainText("Przepływ bug: zaliczone kroki: 5 z 9");
  await openSteps(page);
  await expect(summary(page)).toHaveText("Przepływ bug · 3 rundy przeglądu");
  await expect(stepRow(page, "review/1")).toContainText("Przeszedł wcześniej, a dokumenty się nie zmieniły.");
  await whole(page.getByTestId("task-steps-list"));
});

// `crates/micold-orchestrator/tests/orchestrator/flow_named_e2e.rs` plays the installation and the worker, and runs this
// with `playwright.real.config.ts`: each line that this writes lets the worker go on.
test("against a real orchestrator: a labelled bug shows its flow from start to merge", async ({ page }) => {
  test.skip(!REAL || !process.env.MICOLD_REAL_TASK, "flow_named_e2e.rs runs this one");
  test.setTimeout(120_000);
  const task = process.env.MICOLD_REAL_TASK!;
  await dialRealOrchestrator(page, REAL!);
  await page.setViewportSize(SIZES[0][1]);
  await page.goto("/");
  await openDeskPart(page, "kanban");
  const goOn = () => appendFileSync(process.env.MICOLD_REAL_SEEN!, "+");
  const onCard = page.getByTestId(`task-steps-line-${task}`);
  const openSteps = async () => {
    // The card moves while the worker goes on, and takes its open menu with it: open the menu again.
    await expect(async () => {
      await (await taskAction(page, task, "steps")).click({ timeout: 2_000 });
    }).toPass({ timeout: 30_000 });
    await expect(dialog(page)).toBeVisible();
  };

  goOn();
  await expect(onCard).toContainText(/Flow bug: \d+ of \d+ steps passed/, { timeout: 60_000 });
  await openSteps();
  // The harness may still be on its way there; it waits there until the next `goOn`.
  await expect(summary(page)).toHaveText(/^Flow bug · 2 review rounds$/, { timeout: 60_000 });
  await expect(dialog(page)).toContainText("choose-flow");
  await expect(dialog(page)).toContainText("echo checked");
  for (const name of ["patch-spec", "review-patch", "review-chore"]) await expect(dialog(page)).not.toContainText(name);
  await expect(stepRow(page, "review/1")).toContainText("passed");
  await page.keyboard.press("Escape");
  await expect(dialog(page)).toHaveCount(0);

  goOn();
  await page.getByRole("button", { name: "Show Done" }).click({ timeout: 60_000 });
  await openSteps();
  await expect(stepRow(page, "hand-off/1")).toContainText("passed", { timeout: 30_000 });
  await expect(summary(page)).toHaveText(/^Flow bug · /);
});

// US2: a feature is a design task, then one task for each milestone, all Done here; the dialog Steps of each card
// names its own flow and has no step of another one.
test("against a real orchestrator: the three tasks of a feature show their flows", async ({ page }) => {
  const feature = process.env.MICOLD_REAL_FEATURE;
  test.skip(!REAL || !feature, "flow_named_e2e.rs runs this one");
  test.setTimeout(120_000);
  const [design, first, second] = feature!.split(",");
  await dialRealOrchestrator(page, REAL!);
  await page.setViewportSize(SIZES[0][1]);
  await page.goto("/");
  await openDeskPart(page, "kanban");
  await page.getByRole("button", { name: "Show Done" }).click({ timeout: 60_000 });
  const tasks = [
    { id: design, flow: "design", own: ["review-spec", "review-documents", "hand-off-design"], other: ["implement-milestone"] },
    { id: first, flow: "milestone", own: ["implement-milestone", "review-milestone", "hand-off-milestone"], other: ["review-spec"] },
    { id: second, flow: "milestone", own: ["close-spec", "hand-off-milestone"], other: ["review-spec"] },
  ];
  // A card of a Done task has no steps line; its dialog says the flow.
  for (const task of tasks) {
    await (await taskAction(page, task.id, "steps")).click();
    await expect(summary(page)).toHaveText(new RegExp(`^Flow ${task.flow} · \\d+ review rounds$`));
    for (const name of task.own) await expect(dialog(page)).toContainText(name);
    for (const name of task.other) await expect(dialog(page)).not.toContainText(name);
    await page.keyboard.press("Escape");
    await expect(dialog(page)).toHaveCount(0);
  }
});

// US8, FR-014, FR-015: the card and the dialog of a `plan` task name its flow and have the steps of an epic alone, and
// the project's settings say which steps are for that flow.
test("against a real orchestrator: the plan task of an epic shows its flow on the card and in the settings", async ({ page }) => {
  const task = process.env.MICOLD_REAL_PLAN;
  test.skip(!REAL || !task, "flow_named_e2e.rs runs this one");
  test.setTimeout(120_000);
  await dialRealOrchestrator(page, REAL!);
  await page.setViewportSize(SIZES[0][1]);
  await page.goto("/");
  await openDeskPart(page, "kanban");
  await expect(page.getByTestId(`task-steps-line-${task}`)).toContainText(/Flow plan: \d+ of \d+ steps passed/, { timeout: 60_000 });
  await (await taskAction(page, task!, "steps")).click();
  await expect(summary(page)).toHaveText(/^Flow plan · 2 review rounds$/);
  for (const name of ["write-epic-plan", "review-epic", "seal-epic", "create-epic-issues"]) await expect(dialog(page)).toContainText(name);
  for (const name of ["patch-spec", "review-chore", "implement-milestone", "update-epic"]) await expect(dialog(page)).not.toContainText(name);
  await page.keyboard.press("Escape");
  await expect(dialog(page)).toHaveCount(0);

  await openSettings(page, "projects");
  const settings = page.getByTestId(`project-group-flow-${process.env.MICOLD_REAL_PROJECT}`);
  await expect(settings).toContainText("Flows of the preset: bug, bugfix, design, milestone, chore, plan", { timeout: 20_000 });
  for (const [action, name] of [["build", "write-epic-plan"], ["review", "review-epic"], ["review", "seal-epic"], ["hand-off", "create-epic-issues"]]) {
    const step = settings.getByTestId(`project-flow-action-${action}`).getByTestId(/^project-flow-step-/).filter({ hasText: name });
    await expect(step).toContainText("when the flow is plan");
  }
});
