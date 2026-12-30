// #3141 (contracts/ui.md): the page Token use against the fake backend: the ways in from the board,
// a worker's row and a session (SC-003), reload, Back, the keyboard alone, and both widths, languages
// and schemes under axe.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { boardTask, createCoordinator, dialRealOrchestrator, menuHasFocus, openAllSessions, openDeskPart, openFromOverview, openSettings, pushChange, REAL, seedChildren, signInToDesk, startInLocale } from "./helpers";

async function board(page: Page, width = 1280): Promise<void> {
  await page.setViewportSize({ width, height: 900 });
  await signInToDesk(page);
  await createCoordinator(page, "use-c");
  await openDeskPart(page, "kanban");
  await pushChange(page, boardTask("a", "ci", 0, { unit: "u1" }));
  // On a phone one column shows at a time (3069).
  if (width < 600) await page.getByRole("radio", { name: /^CI / }).click();
  await expect(page.getByTestId("task-a")).toBeVisible();
}

/** The part, the source and the tool that cost most stand on the page (SC-003). */
async function mostExpensive(page: Page): Promise<void> {
  await expect(page.getByTestId("token-use-parts").locator('[data-testid^="token-use-part-"]').first()).toHaveAttribute("data-testid", "token-use-part-implementation");
  await expect(page.getByTestId("token-use-sources").locator('[data-testid^="token-use-source-"]').first()).toHaveAttribute("data-testid", "token-use-source-conversation");
  await expect(page.getByTestId("token-use-tools")).toContainText("Read");
}

test.beforeEach(async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
});

test("from the board to the most expensive part, source and tool in two steps, and Back", async ({ page }) => {
  await board(page);
  await page.getByTestId("task-menu-a").click();
  await page.getByTestId("task-tokens-a").click();
  await expect(page).toHaveURL(/\/token-use\?.*of=task/);
  await expect(page.getByTestId("token-use-title")).toHaveText("Token use: task a");
  await mostExpensive(page);
  await expect(page.getByTestId("token-use-sessions")).toContainText("first implementation session");
  await page.goBack();
  await expect(page.getByTestId("task-a")).toBeVisible();
});

test("from a worker's row and from a session", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await signInToDesk(page);
  await createCoordinator(page, "use-c");
  await seedChildren(page);
  await page.getByTestId("coordinator-tab-chat").click();
  await page.getByTestId("desk-worker-menu-u1").click();
  await page.getByTestId("desk-worker-tokens-u1").click();
  await expect(page.getByTestId("token-use-total")).toBeVisible();
  await page.getByTestId("token-use-back").click();

  await openAllSessions(page);
  await openFromOverview(page, "feature-3", "session 5");
  await page.getByTestId("session-menu").click();
  await page.getByTestId("token-use-action").click();
  await expect(page).toHaveURL(/of=session/);
  await expect(page.getByTestId("token-use-total")).toBeVisible();
});

test("a reload keeps the page and its sorting", async ({ page }) => {
  await page.goto("/token-use?of=session&id=d1-p1-l1-s1");
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("token-use-total")).toBeVisible();
  await page.reload();
  const signIn = page.getByRole("button", { name: /GitHub/ });
  await expect(signIn.or(page.getByTestId("token-use-total"))).toBeVisible();
  if (await signIn.isVisible()) await signIn.click();
  await expect(page.getByTestId("token-use-total")).toBeVisible();
  await expect(page).toHaveURL(/of=session&id=d1-p1-l1-s1/);
});

test("the keyboard alone opens the page, sorts and goes back", async ({ page }) => {
  await board(page);
  await page.getByTestId("task-menu-a").focus();
  await page.keyboard.press("Enter");
  await menuHasFocus(page.getByTestId("task-tokens-a"));
  await page.getByTestId("task-tokens-a").focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("token-use-total")).toBeVisible();
  await page.getByRole("button", { name: "Sort by CI fixes" }).focus();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/sort=ci_fixes/);
  await expect(page.locator('[data-testid^="token-use-session-"]').first()).toHaveAttribute("data-testid", "token-use-session-use-worker-2");
  await page.getByTestId("token-use-back").focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("task-a")).toBeVisible();
});

for (const [width, locale, scheme] of [
  [360, "en", "light"],
  [360, "pl", "dark"],
  [1440, "en", "dark"],
  [1440, "pl", "light"],
] as const) {
  test(`${width}px in ${locale}, ${scheme}: nothing overflows and axe finds nothing`, async ({ page }) => {
    await startInLocale(page, locale);
    await page.emulateMedia({ reducedMotion: "reduce", colorScheme: scheme });
    await board(page, width);
    await page.getByTestId("task-menu-a").click();
    await page.getByTestId("task-tokens-a").click();
    await expect(page.getByTestId("token-use-sessions")).toBeVisible();
    await expect(page.getByTestId("token-use-title")).toContainText(locale === "pl" ? "Zużycie tokenów" : "Token use");
    // With every source's named parts open: a long name wraps.
    const rows = page.getByTestId("token-use-sources").locator('[data-testid^="token-use-source-"]');
    const folds = rows.locator('[aria-expanded="false"]');
    await expect(folds.first()).toBeVisible();
    while ((await folds.count()) > 0) await folds.first().click();
    const overflow = await page.getByTestId("token-use-page").evaluate((n) => [n, ...Array.from(n.querySelectorAll("*"))].some((e) => e.getBoundingClientRect().right > window.innerWidth + 1));
    expect(overflow).toBe(false);
    const found = (await new AxeBuilder({ page }).include('[data-testid="token-use-page"]').analyze()).violations;
    expect(found.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
  });
}

const APP = "remote:github.com/acme-org/app";

async function coordinatorPage(page: Page): Promise<void> {
  await createCoordinator(page, "use-c");
  await page.getByTestId("desk-menu").click();
  await page.getByTestId("coordinator-token-use").click();
  await expect(page).toHaveURL(/of=coordinator/);
}

async function projectPage(page: Page): Promise<void> {
  await openSettings(page, "projects");
  await page.getByTestId(`project-token-use-${APP}`).click();
  await expect(page).toHaveURL(/of=project/);
}

test("from the desk to the coordinator's most expensive part in two steps", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await signInToDesk(page);
  await coordinatorPage(page);
  await expect(page.getByTestId("token-use-title")).toHaveText("Token use: use-c");
  await expect(page.getByTestId("token-use-parts").locator('[data-testid^="token-use-part-"]').first()).toHaveAttribute("data-testid", "token-use-part-user");
  await expect(page.getByTestId("token-use-measures")).toBeVisible();
});

test("from the project card: a period and sorting, a row, and Back to the same list", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await signInToDesk(page);
  await projectPage(page);
  await expect(page.getByTestId("token-use-title")).toHaveText("Token use: app");
  await page.getByTestId("token-use-period").click();
  await page.getByTestId("token-use-period-d7").click();
  await expect(page).toHaveURL(/period=d7/);
  await page.getByRole("button", { name: "Sort by Plan" }).click();
  await expect(page).toHaveURL(/sort=plan/);
  await page.getByRole("link", { name: "Token use dashboard" }).click();
  await expect(page).toHaveURL(/of=task&id=use-task-2/);
  await page.goBack();
  await expect(page).toHaveURL(/of=project/);
  await expect(page).toHaveURL(/period=d7/);
  await expect(page).toHaveURL(/sort=plan/);
  await expect(page.locator('[data-testid^="token-use-task-"]').first()).toHaveAttribute("data-testid", "token-use-task-use-task-2");
});

for (const [width, locale, scheme] of [
  [360, "en", "light"],
  [360, "pl", "dark"],
  [1440, "pl", "light"],
  [1440, "en", "dark"],
] as const) {
  test(`a project and a coordinator at ${width}px in ${locale}, ${scheme}: nothing overflows and axe finds nothing`, async ({ page }) => {
    await startInLocale(page, locale);
    await page.emulateMedia({ reducedMotion: "reduce", colorScheme: scheme });
    await page.setViewportSize({ width, height: 900 });
    await signInToDesk(page);
    await createCoordinator(page, "use-c");
    for (const address of [`/token-use?of=project&id=${encodeURIComponent(APP)}`, "/token-use?of=coordinator&id=use-removed"]) {
      await page.goto(address);
      const signIn = page.getByRole("button", { name: /GitHub/ });
      await expect(signIn.or(page.getByTestId("token-use-measures"))).toBeVisible();
      if (await signIn.isVisible()) await signIn.click();
      await expect(page.getByTestId("token-use-measures")).toBeVisible();
      // The project has more than 5 suggestions, the coordinator 5.
      const all = page.getByTestId("token-use-suggestions-all");
      await expect(all).toHaveCount(address.includes("of=project") ? 1 : 0);
      if (await all.count()) await all.click();
      const folded = page.getByTestId("token-use-suggestions").locator('[aria-expanded="false"]').filter({ hasText: /\(\d+\)$/ });
      while ((await folded.count()) > 0) await folded.first().click();
      if (width < 600) await expect(page.getByTestId("token-use-sort")).toBeVisible();
      // The bar's title is read whole, beside the period.
      expect(await page.getByTestId("token-use-title").evaluate((n) => n.scrollWidth <= n.clientWidth && n.scrollHeight <= n.clientHeight + 1)).toBe(true);
      const overflow = await page.getByTestId("token-use-page").evaluate((n) => [n, ...Array.from(n.querySelectorAll("*"))].some((e) => e.getBoundingClientRect().right > window.innerWidth + 1));
      expect(overflow).toBe(false);
      // As rtl.spec.ts: that one rule is left out, which reads a SelectField's "Label: value" as other words
      // than its label and value on two lines.
      const found = (await new AxeBuilder({ page }).include('[data-testid="token-use-page"]').disableRules(["label-content-name-mismatch"]).analyze()).violations;
      expect(found.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
    }
  });
}

test("a suggestion is marked not useful and done, stays so when the page is opened again, and is taken back", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await signInToDesk(page);
  await projectPage(page);
  const row = page.getByTestId("token-use-suggestion-oversized_output-cargo test");
  await page.getByTestId("token-use-suggestion-menu-oversized_output-cargo test").click();
  await page.getByTestId("suggestion-not-useful").click();
  await expect(row).toHaveCount(0);
  // The mock forgets on a reload; leaving the page and coming back asks it again.
  await page.getByTestId("token-use-back").click();
  await page.getByTestId(`project-token-use-${APP}`).click();
  await expect(row).toHaveCount(0);
  await page.getByRole("button", { name: "Not useful (2)" }).click();
  await page.getByTestId("token-use-mark-menu-oversized_output-cargo test").click();
  await page.getByTestId("suggestion-open").click();
  await expect(row).toBeVisible();
  await page.getByTestId("token-use-suggestion-menu-oversized_output-cargo test").click();
  await page.getByTestId("suggestion-done").click();
  await expect(page.getByTestId("token-use-done-date")).toHaveValue(new Date().toISOString().slice(0, 10));
  await page.getByTestId("token-use-done-confirm").click();
  await expect(row).toHaveCount(0);
  await page.getByRole("button", { name: "Done (3)" }).click();
  await expect(page.getByTestId("token-use-done-oversized_output-cargo test")).toContainText("Needs 3 more tasks");
});

test("the evidence link shows the row below", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 600 });
  await signInToDesk(page);
  await projectPage(page);
  await page.getByTestId("token-use-suggestion-ci_fixes-ci_fixes").getByRole("link", { name: "Show the evidence" }).click();
  await expect(page.getByTestId("token-use-task-use-task-1")).toBeInViewport();
});

// T060: (a) to (c) of plan.md M1 over the real protocol. `crates/micold-orchestrator/tests/orchestrator/token_use_e2e.rs`
// plays the task to its merge, releases the worker, restarts the orchestrator and runs this with its own view in hand.
test("against a real orchestrator and daemon: a released task's parts, sources and largest output", async ({ page }) => {
  test.skip(!REAL, "token_use_e2e.rs runs this one");
  type Figures = { total: number };
  const view = JSON.parse(process.env.MICOLD_E2E_VIEW!) as {
    total: Figures;
    parts: { part: string; figures: Figures }[];
    sources: { source: string; figures: Figures }[];
    outputs: { label: string; tokens: number }[];
    tools: { tool: string }[];
  };
  const shown = (n: number) => new Intl.NumberFormat("en").format(n);
  const sum = (rows: { figures: Figures }[]) => rows.reduce((n, r) => n + r.figures.total, 0);
  await dialRealOrchestrator(page, REAL!);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(`/token-use?of=task&id=${process.env.MICOLD_E2E_TASK}`);
  await expect(page.getByTestId("token-use-total-number")).toHaveText(shown(view.total.total));
  // (a) the CI fixes apart, and the parts add up to the total.
  expect(sum(view.parts)).toBe(view.total.total);
  for (const part of ["plan", "implementation", "ci_fixes"]) {
    const of = view.parts.filter((p) => p.part === part);
    await expect(page.getByTestId(`token-use-part-${part}`)).toContainText(shown(sum(of)));
  }
  // (b) the sources add up to the total, each marked as estimated.
  expect(sum(view.sources)).toBe(view.total.total);
  for (const s of view.sources.filter((s) => s.figures.total > 0)) {
    const row = page.getByTestId(`token-use-source-${s.source}`);
    await expect(row).toContainText(shown(s.figures.total));
    await expect(row).toContainText("estimate");
  }
  // (c) the largest output and tool.
  await expect(page.getByTestId("token-use-tools")).toContainText(view.tools[0]!.tool);
  const largest = page.getByTestId("token-use-outputs");
  await expect(largest).toContainText(view.outputs[0]!.label);
  await expect(largest).toContainText(shown(view.outputs[0]!.tokens));
  // US7: the project's page suggests a change to that output; marked done there, it moves to Done (T091).
  const project = JSON.parse(process.env.MICOLD_E2E_PROJECT_VIEW!) as { suggestions: { rule: string; key: string; weighted: number }[] };
  const found = project.suggestions[0]!;
  const id = `${found.rule}-${found.key}`;
  await page.goto(`/token-use?of=project&id=${encodeURIComponent(process.env.MICOLD_E2E_PROJECT!)}`);
  const suggestion = page.getByTestId(`token-use-suggestion-${id}`);
  await expect(suggestion).toContainText("Long outputs of “Read”");
  await expect(suggestion).toContainText("big.txt");
  await expect(suggestion).toContainText(`(${shown(found.weighted)} weighted)`);
  await page.getByTestId(`token-use-suggestion-menu-${id}`).click();
  await page.getByTestId("suggestion-done").click();
  await page.getByTestId("token-use-done-confirm").click();
  await expect(suggestion).toHaveCount(0);
  await page.getByRole("button", { name: "Done (1)" }).click();
  await expect(page.getByTestId(`token-use-done-${id}`)).toContainText(`Done on ${new Date().toISOString().slice(0, 10)}`);
});
