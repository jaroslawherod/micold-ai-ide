// #3060 US4 (T047): the card of a task whose start was refused for its project's flow says what is wrong and where, or
// what could not be read, wide and on a phone, against the mock. The last case is the same against a real orchestrator.
import { writeFileSync } from "node:fs";
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { boardTask, createCoordinator, dialRealOrchestrator, openDeskPart, pushChange, REAL, signInToDesk } from "./helpers";

const SIZES = [
  ["wide", { width: 1280, height: 900 }],
  ["phone", { width: 390, height: 844 }],
] as const;
/** Longer than a phone is wide, without a space. */
const LONG = `.micold/flow/steps/${"licences-of-all-that-we-ship".repeat(3)}/step.toml`;
const MISTAKES = [
  { file: ".micold/flow/flow.toml", line: 4, where: "chek", reason: 'unknown action "chek", did you mean "check"?' },
  { file: LONG, line: 12, where: "licences", reason: 'the project has not set up the MCP server "tracker"' },
  { file: ".micold/prompts/worker.md", reason: "a placeholder is not closed" },
];
const mistakes = (more?: number) => ({ kind: "mistakes", commit: "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d", mistakes: MISTAKES, ...(more ? { more } : {}) });
const refusal = (page: Page, id = "a") => page.getByTestId(`task-flow-refusal-${id}`);

async function board(page: Page, size: { width: number; height: number }): Promise<void> {
  await page.setViewportSize(size);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signInToDesk(page);
  await createCoordinator(page, "flow-c");
  await openDeskPart(page, "kanban");
}

/** Nothing of the refusal is outside its card or cut, and nothing of the card is outside the page. */
async function whole(page: Page, id = "a"): Promise<void> {
  const card = (await page.getByTestId(`task-${id}`).boundingBox())!;
  expect(card.x + card.width).toBeLessThanOrEqual(page.viewportSize()!.width);
  const outside = await refusal(page, id).evaluate((box) => {
    const right = box.parentElement!.getBoundingClientRect().right;
    const all = [box as HTMLElement, ...Array.from(box.querySelectorAll<HTMLElement>("*"))];
    // A run inside a line has no width of its own, but its lines have a place.
    const over = all.filter((n) => Array.from(n.getClientRects()).some((r) => r.right > right + 0.5) || (n.clientWidth > 0 && n.scrollWidth > n.clientWidth + 1));
    return over.map((n) => n.textContent);
  });
  expect(outside).toEqual([]);
}

for (const [name, size] of SIZES) {
  test(`${name}: every mistake is on the card with its file and line, until a start succeeds`, async ({ page }) => {
    await board(page, size);
    await pushChange(page, boardTask("a", "todo", 0, { flow_refusal: mistakes(3) }));
    const shown = refusal(page);
    await expect(shown).toContainText("Not started: the flow files have mistakes.");
    for (const { file, line, reason } of MISTAKES) await expect(shown).toContainText(`${file}${line ? `:${line}` : ""}: ${reason}`);
    await expect(shown).toContainText("and 3 more");
    await expect(shown).toContainText("1a2b3c4");
    await expect(shown.getByRole("link", { name: "What each mistake means (user guide)" })).toHaveAttribute("href", /project-flows\.html#mistakes$/);
    await whole(page);
    const result = await new AxeBuilder({ page }).include('[data-testid="task-flow-refusal-a"]').withRules(["color-contrast", "link-name"]).analyze();
    expect(result.violations.map((v) => v.id)).toEqual([]);

    // The files are corrected and the task is started again: it moves on, and the reason is gone.
    await pushChange(page, boardTask("a", "plan", 0));
    if (name === "phone") await page.getByRole("radio", { name: /^Plan / }).click();
    await expect(page.getByTestId("task-a")).toBeVisible();
    await expect(refusal(page)).toHaveCount(0);
  });

  test(`${name}: what could not be read and an issue that is not ready have titles of their own`, async ({ page }) => {
    await board(page, size);
    await pushChange(page, boardTask("a", "todo", 0, { flow_refusal: { kind: "unreadable", reason: "refused", detail: `${LONG}: GitHub answered 401: Bad credentials` } }));
    await pushChange(page, boardTask("b", "todo", 1, { flow_refusal: { kind: "not_ready", missing: ["No acceptance lines", "The scope names no daemon"] } }));
    await expect(refusal(page)).toContainText("Not started: the project's flow could not be read.");
    await expect(refusal(page)).toContainText("GitHub refused");
    await expect(refusal(page)).toContainText("GitHub answered 401: Bad credentials");
    await expect(refusal(page, "b")).toContainText("Back in To do: the issue is not ready.");
    await expect(refusal(page, "b")).toContainText("No acceptance lines");
    await expect(refusal(page, "b")).toContainText("The scope names no daemon");
    await whole(page);
    await whole(page, "b");
    await refusal(page).getByRole("link", { name: "Open the project's settings" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByTestId("settings-body-projects")).toBeVisible();
  });
}

// `crates/micold-orchestrator/tests/orchestrator/flow_refusal_e2e.rs` plays the installation and runs this with
// `playwright.real.config.ts`: it starts the task before, and again once the card had the mistakes.
test("against a real orchestrator: a refused start is on its card until the next one succeeds", async ({ page }) => {
  test.skip(!REAL, "flow_refusal_e2e.rs runs this one");
  await dialRealOrchestrator(page, REAL!);
  await page.setViewportSize(SIZES[0][1]);
  await page.goto("/");
  await openDeskPart(page, "kanban");
  const task = process.env.MICOLD_REAL_TASK!;
  await expect(refusal(page, task)).toContainText("Not started: the flow files have mistakes.");
  for (const mistake of JSON.parse(process.env.MICOLD_REAL_MISTAKES!) as string[]) await expect(refusal(page, task)).toContainText(mistake);
  writeFileSync(process.env.MICOLD_REAL_SEEN!, "");
  // The second start reads and checks the files first.
  await expect(refusal(page, task)).toHaveCount(0, { timeout: 20_000 });
  await expect(page.getByTestId(`task-${task}`)).toBeVisible();
});
