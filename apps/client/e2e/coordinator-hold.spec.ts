// #2956 US4: tasks on hold and first tasks on the board, against the fake backend that
// `packages/protocol/tests/mockBoardContract.test.ts` holds to the orchestrator's answers: the marks and
// counts, the choice of tasks to hold by keyboard on a phone, a second window, a viewer, Polish, long
// and right-to-left text, and both themes.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { boardColumn, boardTask, createCoordinator, openDeskPart, provisionMock, pushChange, signInToDesk, startInLocale } from "./helpers";

const RULES = ["color-contrast", "button-name", "label", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value", "aria-valid-attr", "scrollable-region-focusable"];
const PLAN_FULL = [
  ["a", "plan", { title: "Paging bug" }],
  ["b", "plan", { title: "Search filter", blocks: [{ cause: "question" }] }],
  ["c", "plan", { title: "Login form" }],
  ["x", "todo", { title: "Fix the checks on main", after: "c" }],
] as const;

async function open(page: Page, width = 1280): Promise<void> {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signInToDesk(page);
  await createCoordinator(page, "board-c");
  await page.setViewportSize({ width, height: width < 600 ? 844 : 900 });
  await openDeskPart(page, "kanban");
}

const seed = async (page: Page) => {
  for (const [at, [id, phase, extra]] of PLAN_FULL.entries()) await pushChange(page, boardTask(id, phase, at, extra));
};
const dialog = (page: Page) => page.getByTestId("run-first-dialog");
const violations = async (page: Page, within: string, rules = RULES) => {
  const result = await new AxeBuilder({ page }).include(`[data-testid="${within}"]`).withRules(rules).analyze();
  return result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`);
};
const fits = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);

test("a task is run first in the place of one the user picks, which is resumed later", async ({ page }) => {
  await open(page);
  await seed(page);
  await page.getByRole("button", { name: "Run first: Fix the checks on main" }).click();
  await expect(page.getByTestId("run-first-enough")).toContainText("Not enough yet");
  await expect(page.getByTestId("run-first-before-c")).toContainText("cannot be put on hold");
  // A task that cannot be picked has no box, and its title is in line with the others.
  const left = async (title: string) => (await dialog(page).getByText(title, { exact: true }).boundingBox())!.x;
  expect(await left("Login form")).toBeCloseTo(await left("Paging bug"), 0);
  await page.getByRole("checkbox", { name: /^Paging bug/ }).click();
  await expect(page.getByTestId("run-first-enough")).toContainText("Enough: 1 task goes on hold.");
  await dialog(page).getByRole("button", { name: "Run first" }).click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.getByTestId("task-hold-mark-a")).toContainText("so that Fix the checks on main runs first");
  await expect(page.getByTestId(`${boardColumn("plan")}-on-hold`)).toHaveText("1 on hold");
  await expect(page.getByTestId(`${boardColumn("plan")}-count`)).toHaveText("2/3");
  await expect(page.getByTestId("task-first-mark-x")).toContainText("First");
  await page.getByRole("button", { name: "Resume Paging bug" }).click();
  await expect(page.getByTestId("task-hold-mark-a")).toHaveCount(0);
  await page.getByRole("button", { name: "Not first any more: Fix the checks on main" }).click();
  await expect(page.getByTestId("task-first-mark-x")).toHaveCount(0);
});

test("it is done with the keyboard alone on a phone, and the dialog fits", async ({ page }) => {
  await open(page, 390);
  await seed(page);
  await page.getByRole("button", { name: "Run first: Fix the checks on main" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("run-first-takers")).toBeVisible();
  const box = (await dialog(page).boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(390);
  expect((await page.getByTestId("run-first-submit").boundingBox())!.height).toBeGreaterThanOrEqual(40);
  expect(await violations(page, "run-first-dialog")).toEqual([]);
  await page.getByRole("checkbox", { name: /^Search filter/ }).focus();
  await page.keyboard.press("Space");
  await expect(page.getByRole("checkbox", { name: /^Search filter/ })).toBeChecked();
  await page.getByTestId("run-first-submit").focus();
  await page.keyboard.press("Enter");
  await expect(dialog(page)).toHaveCount(0);
  await page.getByRole("radio", { name: /^Plan / }).click();
  await expect(page.getByTestId("task-hold-mark-b")).toBeVisible();
  expect(await fits(page)).toBe(true);
  // Escape leaves everything as it is.
  await page.getByRole("button", { name: "Run first: Paging bug" }).click();
  await expect(dialog(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.getByTestId("task-first-mark-a")).toHaveCount(0);
});

test("on a short window the dialog keeps its title and buttons in view and its list scrolls", async ({ page }) => {
  await open(page);
  await seed(page);
  for (const at of [4, 5, 6, 7, 8]) await pushChange(page, boardTask(`m${at}`, "plan", at, { title: `More work ${at}` }));
  await page.setViewportSize({ width: 844, height: 390 });
  await page.getByTestId("task-first-x").click();
  const inView = async () => {
    await expect(dialog(page).getByText("Run Fix the checks on main first", { exact: true })).toBeInViewport({ ratio: 1 });
    for (const id of ["run-first-dialog", "run-first-enough", "run-first-cancel", "run-first-submit"]) await expect(page.getByTestId(id), id).toBeInViewport({ ratio: 1 });
  };
  const last = page.getByRole("checkbox", { name: /^More work 8/ });
  await expect(last).toBeAttached();
  await inView();
  await expect(last).not.toBeInViewport();
  await last.scrollIntoViewIfNeeded();
  await expect(last).toBeInViewport({ ratio: 1 });
  await inView();
  expect(await violations(page, "run-first-dialog")).toEqual([]);
  await last.click();
  await page.getByTestId("run-first-submit").click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.getByTestId("task-hold-mark-m8")).toHaveCount(1);
});

test("a hold in one window shows in the other within 5 s, and a viewer sees it without an action", async ({ page, context }) => {
  const other = await context.newPage();
  for (const window of [page, other]) {
    await open(window);
    await seed(window);
    // Each window has a backend of its own here: the feed's change is what both get.
    await pushChange(window, boardTask("a", "plan", 0, { title: "Paging bug", holds_slot: false, hold: { since: 1_700_000_000, by: { kind: "user", name: "jaro" } } }));
  }
  for (const window of [page, other]) await expect(window.getByTestId("task-hold-mark-a")).toContainText("On hold · jaro", { timeout: 5_000 });
  await provisionMock(other, "setRole", "viewer");
  await expect(other.getByTestId("task-resume-a")).toHaveCount(0);
  await expect(other.getByRole("button", { name: /^(Run first|Put on hold|Resume)/ })).toHaveCount(0);
  await expect(other.getByTestId("task-hold-mark-a")).toBeVisible();
});

test("Polish counts in its own plurals", async ({ page }) => {
  await startInLocale(page, "pl");
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.goto("/");
  await page.getByRole("button", { name: /GitHub/ }).click();
  await createCoordinator(page, "board-c");
  await page.getByTestId("coordinator-tab-kanban").click();
  await seed(page);
  for (const id of ["a", "b"]) await page.getByTestId(`task-hold-${id}`).click();
  await expect(page.getByTestId(`${boardColumn("plan")}-on-hold`)).toHaveText("2 odłożone");
  await expect(page.getByTestId("task-resume-a")).toHaveText("Wznów");
});

test("long and right-to-left text stays inside, on the board and in the dialog", async ({ page }) => {
  await page.addInitScript(() => {
    const set = () => document.documentElement?.setAttribute("dir", "rtl");
    set();
    if (document.documentElement?.getAttribute("dir") !== "rtl") new MutationObserver((_, o) => document.documentElement && (set(), o.disconnect())).observe(document, { childList: true });
  });
  await open(page, 390);
  const title = "תיקון הבדיקות בענף הראשי ".repeat(4).trim();
  await seed(page);
  await pushChange(page, boardTask("a", "plan", 0, { title }));
  await page.getByTestId("task-first-x").click();
  await expect(page.getByTestId("run-first-pick-a")).toContainText(title);
  for (const id of ["run-first-dialog", "run-first-pick-a", "run-first-submit", "run-first-cancel"]) {
    const box = (await page.getByTestId(id).boundingBox())!;
    expect(box.x, id).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width, id).toBeLessThanOrEqual(390);
  }
  expect(await fits(page)).toBe(true);
});

for (const scheme of ["light", "dark"] as const) {
  test(`the four states and the dialog pass axe, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await open(page);
    await seed(page);
    await page.getByTestId("task-hold-a").click();
    await pushChange(page, boardTask("w", "implement", 5, { title: "Resumed task", holds_slot: false, waits_since: 1_700_000_000 }));
    await pushChange(page, boardTask("d", "plan", 4, { title: "Docs" }));
    await page.getByTestId("task-first-x").click();
    await page.getByTestId("run-first-submit").click();
    await expect(page.getByTestId("task-first-lacks-x")).toBeVisible();
    expect(await violations(page, "coordinator-board")).toEqual([]);
    // What is spoken holds what is written on the button.
    for (const id of ["a", "d"]) expect(await violations(page, `task-${id}`, ["label-content-name-mismatch"])).toEqual([]);
    await page.screenshot({ path: `e2e/screenshots-out/board-hold-1280-${scheme}.png`, fullPage: true });
    await page.getByTestId("task-first-x").click();
    await expect(dialog(page)).toBeVisible();
    expect(await violations(page, "run-first-dialog")).toEqual([]);
    await page.screenshot({ path: `e2e/screenshots-out/run-first-1280-${scheme}.png` });
    // On a phone the Board is a view of its own.
    await page.keyboard.press("Escape");
    await page.setViewportSize({ width: 390, height: 844 });
    await openDeskPart(page, "kanban");
    await page.getByTestId("task-first-x").click();
    await expect(dialog(page)).toBeVisible();
    await page.screenshot({ path: `e2e/screenshots-out/run-first-390-${scheme}.png` });
  });
}
