// #3061 US3 (T031): a project's settings show its combined flow, the layer of each step, and why there is none, wide and
// on a phone, against the mock. The last case is the same against a real orchestrator and daemon.
import { existsSync, writeFileSync } from "node:fs";
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { dialRealOrchestrator, openSettings, openSettingsPage, provisionMock, REAL, signIn, signInToDesk, startInLocale } from "./helpers";

const SIZES = [
  ["wide", { width: 1280, height: 900 }],
  ["phone", { width: 390, height: 844 }],
] as const;
const APP = "remote:github.com/acme-org/app";
const COMMIT = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d";
const NEXT = "9f8e7d6c5b4a39281706f5e4d3c2b1a09f8e7d6c";
const MARKUP = "<img src=x onerror=alert(1)> **bold**";
/** Longer than a phone is wide, without a space. */
const LONG = "licences-of-all-that-we-ship".repeat(4);

type Row = Record<string, unknown>;
const step = (id: string, name: string, kind: string, layer: string, more: Row = {}): Row => ({ id, name, kind, layer, part: "default", paths: [], labels: [], ...more });
const action = (name: string, column: string, steps: Row[], more: Row = {}): Row => ({ action: name, column, steps, ...more });
const ACTIONS = [
  action("write-plan", "plan", [step("write-plan/1", "write-plan", "prompt", "preset")]),
  action("check", "implement", [
    step("check/1", "test", "command", "project", { part: "replace", paths: ["src/**", "crates/**"], labels: ["Docs"], flow: ["default"] }),
    step("check/2", LONG, "skill", "framework", { part: "after" }),
  ]),
  action("review", "implement", [], { skipped: `Reviews happen on GitHub. ${MARKUP}` }),
  action("prepare", "todo", []),
  action("hand-off", "done", [step("hand-off/1", "hand-off", "review", "preset")]),
];
const combined = (more: Row = {}): Row => ({ kind: "combined", commit: COMMIT, repository: "app", has_files: true, worker_prompt: "none", actions: ACTIONS, warnings: [], ...more });
const MISTAKES = [
  { file: ".micold/flow/flow.toml", line: 4, where: "chek", reason: 'unknown action "chek", did you mean "check"?' },
  { file: `.micold/flow/steps/${LONG}/step.toml`, line: 12, reason: MARKUP },
  { file: ".micold/prompts/worker.md", reason: "a placeholder is not closed" },
];
const mistakes: Row = { kind: "mistakes", commit: COMMIT, mistakes: MISTAKES, more: 3 };
const unreadable: Row = { kind: "unreadable", reason: "refused", detail: `${LONG}: GitHub answered 401: ${MARKUP}` };

const group = (page: Page) => page.getByTestId(`project-group-flow-${APP}`);
const actionRow = (page: Page, name: string) => group(page).getByTestId(`project-flow-action-${name}`);
const stepRow = (page: Page, id: string) => group(page).getByTestId(`project-flow-step-${id}`);
const again = (page: Page, name = "Read again") => group(page).getByRole("button", { name });

type Answer = Row | "held" | "failed";
type FlowMock = { setProjectFlow(project: string, flow: unknown): void };

/** Tells the mock what the next readings of the project answer; `held` waits for `release`, `failed` is refused. */
async function tell(page: Page, answer: Answer): Promise<void> {
  await page.evaluate(
    ([project, said]) => {
      const world = globalThis as unknown as { __micoldMock: FlowMock; __release?: (flow: unknown) => void };
      const flow =
        said === "held"
          ? new Promise((resolve) => (world.__release = resolve))
          : said === "failed"
            ? () => Promise.reject(new Error("no"))
            : said;
      world.__micoldMock.setProjectFlow(project as string, flow);
    },
    [APP, answer] as const,
  );
}

const release = (page: Page, flow: Row) => page.evaluate((f) => (globalThis as unknown as { __release(flow: unknown): void }).__release(f), flow);

async function open(page: Page, answer: Answer, size: { width: number; height: number } = SIZES[0][1]): Promise<void> {
  await page.setViewportSize(size);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signIn(page);
  await tell(page, answer);
  await openSettings(page, "projects");
  await expect(group(page)).toBeVisible();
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

async function readable(page: Page): Promise<void> {
  const result = await new AxeBuilder({ page }).include(`[data-testid="project-group-flow-${APP}"]`).withTags(["wcag2a", "wcag2aa"]).analyze();
  expect(result.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html).join(" ")}`)).toEqual([]);
}

for (const [name, size] of SIZES) {
  for (const scheme of ["light", "dark"] as const) {
    test(`${name}, ${scheme}: each action with its column, each step with its kind, layer and conditions, and each skip with its reason`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await open(page, combined({ warnings: [".micold/flow/steps/old: nothing uses this step"] }), size);
      const shown = group(page);
      await expect(shown).toContainText("What the next task of this project runs. Read from app at 1a2b3c4.");
      await expect(shown).not.toContainText("no flow files");
      for (const [of, column] of [["write-plan", "Plan"], ["check", "Implement"], ["review", "Implement"], ["prepare", "To do"], ["hand-off", "Done"]] as const)
        await expect(actionRow(page, of)).toContainText(`${of} · ${column}`);
      expect((await shown.getByTestId(/^project-flow-action-/).evaluateAll((all) => all.map((a) => a.getAttribute("data-testid")))).map((id) => id!.slice("project-flow-action-".length))).toEqual(ACTIONS.map((a) => a.action));
      await expect(stepRow(page, "write-plan/1")).toContainText("1. write-plan");
      await expect(stepRow(page, "write-plan/1")).toContainText("prompt · preset");
      await expect(stepRow(page, "write-plan/1")).not.toContainText("when");
      await expect(stepRow(page, "check/1")).toContainText("1. test");
      await expect(stepRow(page, "check/1")).toContainText("command · project · when paths src/**, crates/** · when labels Docs · when the flow is default");
      await expect(stepRow(page, "check/2")).toContainText(`2. ${LONG}`);
      await expect(stepRow(page, "check/2")).toContainText("skill · framework");
      await expect(stepRow(page, "hand-off/1")).toContainText("review · preset");
      await expect(actionRow(page, "review")).toContainText("skipped");
      await expect(actionRow(page, "review")).toContainText(`Reviews happen on GitHub. ${MARKUP}`);
      await expect(actionRow(page, "prepare")).toContainText("This action has no steps.");
      await expect(shown).toContainText(".micold/flow/steps/old: nothing uses this step");
      await expect(shown.locator("img")).toHaveCount(0);
      await expect(again(page)).toHaveCount(1);
      await whole(shown);
      await readable(page);
    });

    test(`${name}, ${scheme}: every mistake and what could not be read, in place of a flow`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await open(page, mistakes, size);
      const shown = group(page);
      const banner = shown.getByRole("alert");
      await expect(banner).toContainText("The flow files have mistakes, so no task can start. Read at commit 1a2b3c4.");
      for (const { file, line, reason } of MISTAKES) await expect(shown).toContainText(`${file}${line ? `:${line}` : ""}: ${reason}`);
      await expect(shown).toContainText("and 3 more");
      await expect(shown.getByRole("link", { name: "What each mistake means (user guide)" })).toHaveAttribute("href", /project-flows\.html#mistakes$/);
      await expect(shown.getByTestId(/^project-flow-action-/)).toHaveCount(0);
      await expect(shown.locator("img")).toHaveCount(0);
      await expect(shown.getByTestId(/-mistakes$/).getByRole("button", { name: "Read again" })).toHaveCount(1);
      await expect(again(page)).toHaveCount(1);
      await whole(shown);
      await readable(page);

      await tell(page, unreadable);
      await again(page).click();
      await expect(banner).toContainText("GitHub refused to answer");
      await expect(shown).toContainText(`GitHub answered 401: ${MARKUP}`);
      await expect(shown).not.toContainText("mistakes");
      await expect(shown).not.toContainText("light flow");
      await expect(shown.getByTestId(/^project-flow-action-/)).toHaveCount(0);
      await expect(again(page)).toHaveCount(1);
      await whole(shown);
      await readable(page);
    });
  }

  test(`${name}: no files of its own, and a worker.md that adds or replaces`, async ({ page }) => {
    await open(page, combined({ has_files: false }), size);
    const shown = group(page);
    await expect(shown).toContainText("This project has no flow files: Micold's light flow is in force.");
    await expect(stepRow(page, "write-plan/1")).toBeVisible();
    await expect(shown.getByRole("alert")).toHaveCount(0);

    await tell(page, combined({ worker_prompt: "addition" }));
    await again(page).click();
    await expect(shown).toContainText(".micold/prompts/worker.md adds to the worker's instructions.");
    await expect(again(page)).toHaveCount(1);
    await whole(shown);

    const replaced = ACTIONS.map((a) => (a.action === "hand-off" ? a : action(a.action as string, a.column as string, [])));
    await tell(page, combined({ worker_prompt: "replacement", has_files: false, actions: replaced }));
    await again(page).click();
    await expect(shown).toContainText(".micold/prompts/worker.md replaces the worker's instructions, so only the hand-off of the flow runs.");
    await expect(shown.getByTestId(/^project-flow-action-/)).toHaveCount(1);
    await expect(stepRow(page, "hand-off/1")).toBeVisible();
  });
}

test("the other settings work while the flow is read, and a second reading keeps what is shown", async ({ page }) => {
  await open(page, "held");
  const shown = group(page);
  await expect(shown.getByTestId(`project-flow-${APP}-loading`)).toBeVisible();
  await expect(again(page)).toHaveCount(0);
  const card = page.getByTestId(`orchestrator-project-${APP}`);
  await card.getByLabel("Git author name for app", { exact: true }).fill("Grace Hopper");
  await card.getByLabel("Git author email for app", { exact: true }).fill("grace@example.org");
  await card.getByRole("button", { name: "Save git author for app" }).click();
  await expect(card.getByText("Git author: Grace Hopper <grace@example.org>")).toBeVisible();
  await release(page, combined());
  await expect(shown).toContainText("at 1a2b3c4");

  await tell(page, "held");
  await again(page).click();
  await expect(again(page)).toBeDisabled();
  await expect(shown).toContainText("at 1a2b3c4");
  await expect(stepRow(page, "check/1")).toBeVisible();
  await release(page, combined({ commit: NEXT }));
  await expect(shown).toContainText("at 9f8e7d6");
  await expect(again(page)).toBeEnabled();
});

test("a request that failed is said so, with a way to ask again", async ({ page }) => {
  await open(page, "failed");
  const shown = group(page);
  await expect(shown.getByRole("alert")).toContainText("Flow unavailable");
  await expect(again(page)).toHaveCount(0);
  await tell(page, combined());
  await shown.getByRole("button", { name: "Retry loading Flow" }).click();
  await expect(stepRow(page, "check/1")).toBeVisible();
});

test("a viewer reads the flow and may ask for it again", async ({ page }) => {
  await page.setViewportSize(SIZES[0][1]);
  await signIn(page);
  await provisionMock(page, "setRole", "viewer");
  await tell(page, combined());
  // A viewer's Settings are one page: the projects, with nothing that changes.
  await openSettingsPage(page);
  await expect(page.getByTestId("settings-viewer-projects")).toBeVisible();
  await expect(stepRow(page, "check/1")).toBeVisible();
  await expect(again(page)).toBeEnabled();
  await tell(page, combined({ commit: NEXT }));
  await again(page).click();
  await expect(group(page)).toContainText("at 9f8e7d6");
});

const PRESET = ["bug", "bugfix", "design", "milestone", "chore", "plan"];
const NAMED = [
  action("build", "implement", [
    step("build/1", "specify", "prompt", "preset", { flow: ["design"] }),
    step("build/2", "fix", "prompt", "preset", { flow: ["bug", "bugfix", "chore"] }),
    step("build/3", "a-step-of-" + LONG, "prompt", "preset", { flow: PRESET }),
  ]),
];

for (const [name, size] of SIZES) {
  test(`${name}: the flows of a preset that has them stand above its steps, and each step says which`, async ({ page }) => {
    await open(page, combined({ actions: NAMED, flows: PRESET }), size);
    const shown = group(page);
    await expect(shown.getByTestId(`project-flow-${APP}-flows`)).toHaveText("Flows of the preset: bug, bugfix, design, milestone, chore, plan");
    await expect(stepRow(page, "build/1")).toContainText("prompt · preset · when the flow is design");
    await expect(stepRow(page, "build/2")).toContainText("when the flow is bug, bugfix or chore");
    await whole(shown);
    await readable(page);
    await tell(page, combined());
    await again(page).click();
    await expect(shown.getByTestId(`project-flow-${APP}-flows`)).toHaveCount(0);
  });
}

test("in Polish the flows are listed in the language of the client", async ({ page }) => {
  await startInLocale(page, "pl");
  await page.setViewportSize(SIZES[1][1]);
  await signInToDesk(page);
  await tell(page, combined({ actions: NAMED, flows: PRESET }));
  await openSettings(page, "projects");
  await expect(group(page)).toContainText("Przepływy zestawu: bug, bugfix, design, milestone, chore, plan");
  await expect(stepRow(page, "build/2")).toContainText("gdy przepływ to bug, bugfix lub chore");
});

test("the group is in the language of the client, and the project's own words stay as they are", async ({ page }) => {
  await startInLocale(page, "pl");
  await page.setViewportSize(SIZES[1][1]);
  await signInToDesk(page);
  await tell(page, combined({ worker_prompt: "addition", has_files: false }));
  await openSettings(page, "projects");
  const shown = group(page);
  await expect(shown).toContainText("Przepływ");
  await expect(shown).toContainText("check · Implementacja");
  await expect(shown).toContainText("polecenie · projekt · gdy ścieżki src/**, crates/**");
  await expect(shown).toContainText("wyłączona");
  await expect(shown).toContainText(`Reviews happen on GitHub. ${MARKUP}`);
  await expect(shown.getByRole("button", { name: "Odczytaj ponownie" })).toBeVisible();
  await whole(shown);
});

test("the pseudo-locale transforms every text of the group", async ({ page }) => {
  await startInLocale(page, "pseudo");
  await page.setViewportSize(SIZES[0][1]);
  await signInToDesk(page);
  await tell(page, combined({ worker_prompt: "addition", has_files: false }));
  await openSettings(page, "projects");
  const shown = group(page);
  await expect(stepRow(page, "check/1")).toBeVisible();
  for (const text of ["Read again", "What the next task", "no flow files", "adds to the worker", "command · project", "when paths", "skipped", "This action has no steps"]) await expect(shown).not.toContainText(text);
  await tell(page, mistakes);
  await shown.getByRole("button").last().click();
  await expect(shown.getByRole("alert")).not.toContainText("The flow files have mistakes");
});

// `crates/micold-orchestrator/tests/orchestrator/project_flow_e2e.rs` plays the installation and runs this with
// `playwright.real.config.ts`: a project with steps of its own, whose files it then breaks.
test("against a real orchestrator: the settings show a project's own steps, and its mistake once one is merged", async ({ page }) => {
  test.skip(!REAL, "project_flow_e2e.rs runs this one");
  const project = process.env.MICOLD_REAL_PROJECT!;
  const real = page.getByTestId(`project-group-flow-${project}`);
  await dialRealOrchestrator(page, REAL!);
  await page.setViewportSize(SIZES[0][1]);
  await page.goto("/");
  await openSettings(page, "projects");
  await expect(real).toContainText(`at ${process.env.MICOLD_REAL_COMMIT!.slice(0, 7)}`, { timeout: 20_000 });
  await expect(real.getByTestId("project-flow-step-check/1")).toContainText("make test");
  await expect(real.getByTestId("project-flow-step-check/1")).toContainText("command · project");
  await expect(real.getByTestId("project-flow-action-review")).toContainText("Reviews happen on GitHub.");
  writeFileSync(process.env.MICOLD_REAL_SEEN!, "");
  // The test breaks the files and says so by removing the mark.
  await expect.poll(() => existsSync(process.env.MICOLD_REAL_SEEN!), { timeout: 30_000 }).toBe(false);
  await real.getByRole("button", { name: "Read again" }).click();
  for (const mistake of JSON.parse(process.env.MICOLD_REAL_MISTAKES!) as string[]) await expect(real).toContainText(mistake, { timeout: 20_000 });
  await expect(real.getByTestId(/^project-flow-action-/)).toHaveCount(0);
});
