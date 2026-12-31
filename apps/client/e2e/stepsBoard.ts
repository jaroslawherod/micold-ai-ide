// What the specs of a task's steps (task-steps.spec.ts, named-flow.spec.ts) share: rows of a flow, and the board with
// one task on it, against the mock.
import AxeBuilder from "@axe-core/playwright";
import { expect, type Locator, type Page } from "@playwright/test";
import { boardTask, createCoordinator, openDeskPart, pushChange, signInToDesk, taskAction } from "./helpers";

export const SIZES = [
  ["wide", { width: 1280, height: 900 }],
  ["phone", { width: 390, height: 844 }],
] as const;
export const NEW = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d";
export const OLD = "9f8e7d6c5b4a39281706f5e4d3c2b1a09f8e7d6c";
/** Longer than a phone is wide, without a space. */
export const LONG = "licences-of-all-that-we-ship".repeat(4);
export const MARKUP = "<img src=x onerror=alert(1)> **bold**";
export const AT = Date.UTC(2026, 11, 30, 14, 2);

export type Row = Record<string, unknown>;
export const of = (commit: string, repository = "app") => ({ repository, commit });
export const step = (id: string, name: string, kind: string, more: Row = {}): Row => ({ id, name, kind: "command", part: "default", state: { kind }, at: null, attempts: 0, code: null, value: null, reason: null, cut: false, commits: [], clean: true, ...more });
export const action = (name: string, column: string, steps: Row[], state: Row = { kind: "runs" }): Row => ({ action: name, column, state, steps });
export const leftOut = (name: string, column: string, why: string) => action(name, column, [step(`${name}/1`, name, "left_out", { state: { kind: "left_out", why } })], { kind: "left_out", why });

export const card = (page: Page) => page.getByTestId("task-a");
export const line = (page: Page) => page.getByTestId("task-steps-line-a");
export const refused = (page: Page) => page.locator('[data-testid^="task-refused-a-"]');
export const dialog = (page: Page) => page.getByTestId("task-steps-dialog");
export const stepRow = (page: Page, id: string) => dialog(page).getByTestId(`task-step-${id}`);
export const actionRow = (page: Page, name: string) => dialog(page).getByTestId(`task-action-${name}`);

export async function board(page: Page, size: { width: number; height: number } = SIZES[0][1]): Promise<void> {
  await page.setViewportSize(size);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signInToDesk(page);
  await createCoordinator(page, "steps-c");
  await openDeskPart(page, "kanban");
}

/** On a phone the column of the task. */
export async function toImplement(page: Page): Promise<void> {
  const column = page.getByRole("radio", { name: /^Implement/ });
  if (await column.count()) await column.click();
}

/** Tells the mock the whole list. */
export async function tell(page: Page, version: string, actions: Row[], more: Row = {}): Promise<void> {
  await page.evaluate((steps) => (globalThis as unknown as { __micoldMock: { setTaskSteps(t: string, s: unknown): void } }).__micoldMock.setTaskSteps("a", steps), { version, steps: { standing: null, actions, ...more } });
}

export const show = (page: Page, steps: Row | undefined, more: Row = {}, phase = "implement") => pushChange(page, boardTask("a", phase, 0, { unit: "u-a", ...(steps ? { steps } : {}), ...more }));

export async function openSteps(page: Page): Promise<void> {
  await (await taskAction(page, "a", "steps")).click();
  await expect(dialog(page)).toBeVisible();
}

/** Nothing in `box` is cut or outside it. */
export async function whole(box: Locator): Promise<void> {
  const over = await box.evaluate((root) => {
    const right = root.getBoundingClientRect().right;
    const all = Array.from(root.querySelectorAll<HTMLElement>("*"));
    return all.filter((n) => Array.from(n.getClientRects()).some((r) => r.right > right + 0.5) || (n.clientWidth > 0 && n.scrollWidth > n.clientWidth + 1)).map((n) => n.textContent);
  });
  expect(over).toEqual([]);
}

export async function readable(page: Page, testId: string): Promise<void> {
  const result = await new AxeBuilder({ page }).include(`[data-testid="${testId}"]`).analyze();
  expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(" ")}`)).toEqual([]);
}
