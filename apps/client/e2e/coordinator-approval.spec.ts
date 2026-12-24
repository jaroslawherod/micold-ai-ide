// #2814 US4, US6 scenario 6 (T047): what the approval gate shows and offers, against the fake backend that
// `packages/protocol/tests/mockBoardContract.test.ts` holds to the orchestrator's answers. What the
// runtime does after a decision (merge, close, ready mark) is `coordinator/board.rs` in `micold-e2e`; here the
// test pushes the row that the runtime would.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { boardColumn, boardPr, boardTask, BOARD_PROJECT, createCoordinator, openSettings, provisionMock, pushChange, signIn } from "./helpers";

const HEAD = "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678";
const NEXT = "ffeeddccbbaa00112233445566778899aabbccdd";
const APPROVED = { kind: "approve", by: "Ann", at: 7, merging: false };
const RULES = ["color-contrast", "button-name", "label", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value", "aria-valid-attr"];

const item = (page: Page, phase: string, id: string) => page.getByTestId(boardColumn(phase)).getByTestId(`task-${id}`);
const count = (page: Page, phase: string) => page.getByTestId(`${boardColumn(phase)}-count`);
const review = (id: string, extra: Record<string, unknown> = {}) => boardTask(id, "review_ship", 0, { unit: `u-${id}`, waiting: { cause: "decision" }, ...extra });
const dialog = (page: Page) => page.getByTestId("decision-dialog");

/** Item `id` in REVIEW/SHIP with one open pull request. */
async function inReview(page: Page, id: string, number: number, extra: Record<string, unknown> = {}): Promise<void> {
  await pushChange(page, boardPr(number, `u-${id}`, HEAD));
  await pushChange(page, review(id, extra));
}

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signIn(page);
  await createCoordinator(page, "gate-c");
  await page.getByTestId("coordinator-tab-kanban").click();
});

test("the owner approves with the keyboard; it merges and is done (s1, s3)", async ({ page }) => {
  await inReview(page, "a", 9);
  await expect(item(page, "review_ship", "a")).toContainText("Waits for the owner's approval");
  await expect(page.getByTestId("task-pr-a-9")).toBeVisible();
  await expect(page.getByTestId("task-since-a")).toBeVisible();
  await page.getByRole("button", { name: "Approve task a" }).focus();
  await page.keyboard.press("Enter");
  await expect(dialog(page)).toContainText(HEAD.slice(0, 12));
  await page.getByTestId("decision-submit").focus();
  await page.keyboard.press("Enter");
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.getByTestId("task-decision-a")).toContainText("Approved by you");
  await pushChange(page, review("a", { waiting: null, decision: { ...APPROVED, merging: true } }));
  await expect(page.getByTestId("task-merging-a")).toContainText("Merging now");
  await pushChange(page, boardTask("a", "done", 0, { holds_slot: false, unit: "u-a", decision: APPROVED }));
  await expect(count(page, "done")).toHaveText("1");
});

test("a full column keeps the next green item in CI (s2)", async ({ page }) => {
  for (let n = 0; n < 10; n += 1) await pushChange(page, review(`r${n}`));
  await pushChange(page, boardTask("next", "ci", 11, { waiting: { cause: "phase", phase: "review_ship" } }));
  await expect(count(page, "review_ship")).toHaveText("10/10");
  await expect(item(page, "ci", "next")).toContainText("Paused: waits for a free place in Review and ship");
});

test("changes need a note and send the item back (s4, s12)", async ({ page }) => {
  await inReview(page, "a", 9);
  await page.getByRole("button", { name: "Ask for changes to task a" }).click();
  await expect(page.getByTestId("decision-submit")).toBeDisabled();
  await dialog(page).getByRole("textbox").fill("Rename the flag.");
  await page.getByTestId("decision-submit").click();
  await expect(item(page, "implement", "a")).toContainText("you asked for changes");
  // Back with the same commit: it needs a new approval.
  await pushChange(page, review("a", { decision: { ...APPROVED, kind: "changes" } }));
  await expect(page.getByRole("button", { name: "Approve task a" })).toBeEnabled();
});

test("changes wait for a place in Implement, and nobody decides meanwhile (s4)", async ({ page }) => {
  for (const id of ["x", "y", "z"]) await pushChange(page, boardTask(id, "implement", 0));
  await inReview(page, "a", 9);
  await page.getByRole("button", { name: "Ask for changes to task a" }).click();
  await dialog(page).getByRole("textbox").fill("Rename the flag.");
  await page.getByTestId("decision-submit").click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(item(page, "review_ship", "a")).toContainText("you asked for changes");
  await expect(page.getByTestId("task-returning-a")).toBeVisible();
  await expect(page.getByRole("button", { name: "Approve task a" })).toHaveCount(0);
});

test("a rejection closes the item or sends it back to To do (s5)", async ({ page }) => {
  await inReview(page, "a", 9);
  await inReview(page, "b", 10);
  for (const [id, choice] of [["a", "End the item"], ["b", "Back to To do"]] as const) {
    await page.getByRole("button", { name: `Reject task ${id}` }).click();
    await page.getByRole("radio", { name: choice }).click();
    await dialog(page).getByRole("textbox").fill("Not now");
    await page.getByTestId("decision-submit").click();
    await expect(dialog(page)).toHaveCount(0);
  }
  await expect(item(page, "todo", "b")).toBeVisible();
  await page.getByRole("button", { name: "Show Done" }).click();
  await expect(page.getByTestId("task-ending-a")).toHaveText("Rejected");
});

test("a commit pushed meanwhile is shown before anything is sent, and voids an approval (s6)", async ({ page }) => {
  await inReview(page, "a", 9);
  await page.getByRole("button", { name: "Approve task a" }).click();
  await pushChange(page, boardPr(9, "u-a", NEXT));
  await expect(page.getByTestId("decision-stale")).toBeVisible();
  await expect(page.getByTestId("decision-submit")).toBeDisabled();
  await page.getByTestId("decision-refresh").click();
  await expect(dialog(page)).toContainText(NEXT.slice(0, 12));
  await page.getByTestId("decision-submit").click();
  await expect(page.getByTestId("task-decision-a")).toContainText("Approved by you");
  await pushChange(page, boardTask("a", "ci", 0, { unit: "u-a", waiting: { cause: "checks" } }));
  await expect(item(page, "ci", "a")).toContainText("Waits for the checks");
  await expect(page.getByTestId("task-decision-a")).toHaveCount(0);
});

test("a conflict and a failed check bring it back; checks that run again hold it (s7, s10, s11)", async ({ page }) => {
  await inReview(page, "a", 9, { decision: APPROVED, waiting: { cause: "checks" } });
  await expect(item(page, "review_ship", "a")).toContainText("Waits for the checks");
  await expect(page.getByTestId("task-decision-a")).toContainText("Approved by Ann");
  await pushChange(page, boardTask("a", "implement", 0, { unit: "u-a", bounces: 1 }));
  await expect(item(page, "implement", "a")).toContainText("Sent back by failed checks: 1/3");
  await expect(page.getByTestId("task-decision-a")).toHaveCount(0);
});

test("an overdue item is under Needs you with what it waits for (s8)", async ({ page }) => {
  await inReview(page, "a", 9, { review_overdue: true });
  await page.getByTestId("coordinator-tab-inbox").click();
  const card = page.getByTestId("needs-you-review-a");
  await expect(card).toContainText("task a");
  await expect(card).toContainText("Waits for the owner's approval");
  await pushChange(page, review("a", { review_overdue: true, decision: APPROVED, waiting: { cause: "github_review" } }));
  await expect(card).toContainText("Waits for a review on GitHub");
  // The drawer, back on the Overview, counts it beside the coordinator's name.
  await page.getByRole("button", { name: "Back" }).click();
  await expect(page.getByTestId("coordinator-row-badge-gate-c")).toHaveText("1");
});

test("a paused dependent frees its place and keeps its approval (s13, s15)", async ({ page }) => {
  await pushChange(page, boardTask("a", "implement", 0));
  await inReview(page, "b", 9, { after: "a", holds_slot: false, waiting: { cause: "dependency" }, decision: APPROVED });
  await expect(count(page, "review_ship")).toHaveText("0/10");
  await expect(item(page, "review_ship", "b")).toContainText("Paused: waits for task a");
  await expect(page.getByTestId("task-decision-b")).toContainText("Approved by Ann");
});

test("a rule of GitHub, a refused merge and a draft say so; a refused merge is tried again (s18, s21)", async ({ page }) => {
  await inReview(page, "a", 9, { decision: APPROVED, waiting: { cause: "github_review" } });
  await expect(page.getByTestId("task-wait-a")).toContainText("Waits for a review on GitHub");
  await inReview(page, "d", 10, { decision: { ...APPROVED, error: "no_access" }, waiting: { cause: "draft" } });
  await expect(item(page, "review_ship", "d")).toContainText("The project's GitHub token may not do this.");
  await inReview(page, "r", 11, { decision: { ...APPROVED, error: "Merge is disabled" }, waiting: { cause: "merge_refused" } });
  await expect(page.getByTestId("task-decision-error-r")).toContainText("GitHub says: Merge is disabled");
  await page.getByRole("button", { name: "Try the merge of task r again" }).click();
  await expect(page.getByTestId("task-decision-error-r")).toHaveCount(0);
});

test("an operator cannot approve and reads why; a viewer decides nothing (s19)", async ({ page }) => {
  await inReview(page, "a", 9);
  await provisionMock(page, "setRole", "operator");
  await expect(page.getByRole("button", { name: "Approve task a" })).toBeDisabled();
  await expect(page.getByTestId("task-approve-why-a")).toHaveText("Only an owner can approve.");
  await expect(page.getByRole("button", { name: "Reject task a" })).toBeEnabled();
  await provisionMock(page, "setRole", "viewer");
  await expect(page.getByRole("button", { name: /^(Approve|Reject|Ask for changes to) task/ })).toHaveCount(0);
  await expect(item(page, "review_ship", "a")).toBeVisible();
});

test("a merge without a decision, and one past Micold, are told apart (s17, s20)", async ({ page }) => {
  await pushChange(page, boardTask("x", "done", 0, { holds_slot: false, decision: { kind: "auto", at: 7, merging: false } }));
  await pushChange(page, boardTask("y", "done", 1, { holds_slot: false, merged_without_approval: true }));
  await page.getByRole("button", { name: "Show Done" }).click();
  await expect(page.getByTestId("task-decision-x")).toContainText("Merged automatically, without an approval");
  await expect(page.getByTestId("task-unapproved-y")).toContainText("Merged on GitHub without the owner's approval");
});

test("the setting names what it would merge, asks, and shows on the board (US6 s6)", async ({ page }) => {
  await inReview(page, "a", 9);
  await page.getByRole("button", { name: "Back" }).click();
  await openSettings(page, "projects");
  await page.getByTestId(`approval-switch-${BOARD_PROJECT}`).click();
  await expect(page.getByTestId("approval-dialog-body")).toContainText("task a");
  await page.getByTestId("approval-dialog-confirm").click();
  await expect(page.getByTestId("approval-dialog")).toHaveCount(0);
  await expect(page.getByTestId(`approval-state-${BOARD_PROJECT}`)).toContainText("Items merge without approval");
  const result = await new AxeBuilder({ page }).include(`[data-testid="project-group-kanban-${BOARD_PROJECT}"]`).withRules(RULES).analyze();
  expect(result.violations.map((v) => v.id)).toEqual([]);
  await page.goBack();
  await page.getByTestId("coordinator-row-gate-c").click();
  await expect(page.getByTestId(`board-${BOARD_PROJECT}-unapproved`)).toContainText("Merges without approval");
});

test("the dialog fits a phone and passes axe", async ({ page }) => {
  await inReview(page, "a", 9);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByTestId("coordinator-tab-kanban").click();
  await page.getByRole("radio", { name: "Review and ship 1/10" }).click();
  await page.getByRole("button", { name: "Reject task a" }).click();
  await expect(dialog(page)).toBeVisible();
  const box = (await dialog(page).boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(390);
  const result = await new AxeBuilder({ page }).include('[data-testid="decision-dialog"]').withRules(RULES).analyze();
  expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
  await page.keyboard.press("Escape");
  await expect(dialog(page)).toHaveCount(0);
});
