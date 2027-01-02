// The screens the visual regression and the geometry spec cover (#2381 M4). Ported from the M0 audit
// capture, trimmed to the states that differ in structure: near-duplicates are dropped (the tool-edge-case and
// long-transcript transcripts, the forget-project dialog, the changes view of a root).
// Kept: sign-in, overview (with and without a daemon), drawer, transcript with tool cards, offline banner,
// session and composer menus, changes of a worktree, the new-session, add-project and new-worktree
// dialogs (both steps of new-session), project setup, the forget and end-session confirmations, a select field's
// menu, Settings (each tab but Users); the
// coordinator desk with its menu, a plan near its limit, its rail and its Edit dialog (#3030), a task with its steps and a project's flow (#3061), a task's settings (#3247). M5 adds a screen here
// when an area adds one.
import type { Page } from "@playwright/test";
import { boardPr, boardTask, openDeskPart, openSettingsPage, pushChange, queueControl } from "../helpers";

export interface Screen {
  name: string;
  /** Extra query for the mock build; `null` = not signed in. */
  query: string | null;
  /** On the coordinator desk, with two running coordinators, instead of All sessions; a `query` takes the place of theirs. */
  desk?: true;
  /** On the desk: what the mock holds before the sign-in. */
  before?: (page: Page) => Promise<unknown>;
  /** Steps after sign-in; `narrow` tells a step the navigation drawer is modal. */
  steps: (page: Page, narrow: boolean) => Promise<void>;
}

type Mock = Record<string, (...args: unknown[]) => unknown>;
const mock = (page: Page, fn: string, ...args: unknown[]) =>
  page.evaluate(([f, a]) => (globalThis as unknown as { __micoldMock: Mock }).__micoldMock[f as string]!(...(a as unknown[])), [fn, args] as const);
const tid = (page: Page, id: string) => page.getByTestId(id);
const openNav = async (page: Page, narrow: boolean) => {
  if (narrow) await tid(page, "nav-toggle").click();
};
/** The first daemon's plan usage, with no reset time: it would change with the clock. */
const plan = (page: Page, usedTenths: number) => mock(page, "setPlanUsage", "d1", { windows: [{ key: "five_hour", name: "5-hour", usedTenths }], headline: 0, warnPercent: 80, obtainedAt: 1 });
const openFirstSession = async (page: Page, narrow: boolean) => {
  await openNav(page, narrow);
  await tid(page, "session-row").first().click();
  await tid(page, "session-title").waitFor();
};

const SESSION = "d1-p1-l1-s1";
const BUSY = { phase: "busy", turn: 7, stop: "none" };
const waits = (id: number, text: string, ...names: string[]) => ({ id, text, pictures: names.map((name) => ({ name, size: 3 })) });
const WAITING = [waits(1, "Then run the tests"), waits(2, "A message long enough to be shortened in its row: also update the guide, the changelog and every caller of the old name", "screen.png", "diagram.png"), waits(3, "Commit the result")];
/** Opens the first session and gives it a turn, a hold and a queue (#3001). */
const openQueue = async (page: Page, narrow: boolean, turn: object, hold: boolean, input: object = {}) => {
  await openFirstSession(page, narrow);
  await mock(page, "setSessionInput", SESSION, { turn, hold, queue: WAITING, ...input });
  await tid(page, "queue-card").waitFor();
};

const NEW_COMMIT = "1a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c4d";
const OLD_COMMIT = "9f8e7d6c5b4a39281706f5e4d3c2b1a09f8e7d6c";
/** A task on the board whose flow is under way and whose pull request was refused (#3061). */
const openStepsCard = async (page: Page, narrow: boolean) => {
  await openDeskPart(page, "kanban");
  const step = (id: string, name: string, kind: string, more: object = {}) => ({ id, name, kind: "command", part: "default", state: { kind }, at: null, attempts: 0, code: null, value: null, reason: null, cut: false, commits: [], clean: true, ...more });
  const of = (commit: string) => [{ repository: "app", commit }];
  const left = { kind: "left_out", why: "fast_path" };
  const actions = [
    { action: "write-plan", column: "plan", state: left, steps: [step("write-plan/1", "write-plan", "left_out", { state: left })] },
    { action: "build", column: "implement", state: { kind: "runs" }, steps: [step("build/1", "build", "passed")] },
    {
      action: "check",
      column: "implement",
      state: { kind: "runs" },
      steps: [
        step("check/1", "test", "passed", { commits: of(NEW_COMMIT), attempts: 1 }),
        step("check/2", "licences", "did_not_apply", { code: "paths", value: "docs/**", commits: of(NEW_COMMIT) }),
        step("check/3", "lint", "failed", { code: "exit", value: "3", commits: of(NEW_COMMIT), clean: false, attempts: 2 }),
      ],
    },
    { action: "review", column: "implement", state: { kind: "runs" }, steps: [step("review/1", "review", "passed", { commits: of(OLD_COMMIT) }), step("review/2", "second look", "under_way")] },
    { action: "announce", column: "implement", state: { kind: "skipped", reason: "Reviews happen on GitHub." }, steps: [] },
    { action: "hand-off", column: "done", state: { kind: "runs" }, steps: [step("hand-off/1", "hand-off", "not_reached")] },
  ];
  await mock(page, "setTaskSteps", "steps", { version: "1.1", steps: { standing: null, actions } });
  await pushChange(page, boardPr(5, "u-steps", NEW_COMMIT));
  const missing = [
    { action: "check", id: "check/1", name: "test", known: { kind: "other_commit", result: "passed", commit: OLD_COMMIT } },
    { action: "review", id: "review/1", name: "review", known: { kind: "never_ran" } },
  ];
  const standing = { action: "review", step: "review/2", name: "second look", stopped: false };
  await pushChange(page, boardTask("steps", "implement", 0, { title: "Add the export", unit: "u-steps", steps: { known: true, version: "1.1", standing, passed: 3, total: 7 }, refused_reports: [{ repository: "app", number: 5, commit: NEW_COMMIT, missing }] }));
  if (narrow) await page.getByRole("radio", { name: /^Implement/ }).click();
  await tid(page, "task-steps").waitFor();
};

const openDetails = async (page: Page) => {
  await page.getByRole("button", { name: "New session", exact: true }).first().click();
  await tid(page, "new-session-next").click();
  await tid(page, "new-session-mode-select").waitFor();
};

export const screens: Screen[] = [
  { name: "sign-in", query: null, steps: async (page) => { await page.getByRole("button", { name: /GitHub/ }).waitFor(); } },
  { name: "overview", query: "", steps: async () => {} },
  { name: "overview-no-daemon", query: "?mock-daemons=offline", steps: async () => {} },
  // A fresh install while its daemon starts, failed to start or was stopped (#3074).
  { name: "overview-waiting", query: "?mock-daemons=waiting", steps: async (page) => { await tid(page, "no-daemon-waiting").waitFor(); } },
  { name: "overview-stopped", query: "?mock-daemons=none", steps: async (page) => { await tid(page, "no-daemon-none").waitFor(); } },
  { name: "desk-start-failed", query: "?mock-daemons=failed", desk: true, steps: async (page) => { await tid(page, "no-daemon-failed").waitFor(); } },
  { name: "add-project-start-failed", query: "?mock-daemons=failed", steps: async (page, narrow) => { await openNav(page, narrow); await tid(page, "add-project-action").click(); await tid(page, "add-project-dialog").getByTestId("no-daemon-failed").waitFor(); } },
  { name: "drawer-open", query: "", steps: async (page, narrow) => { await openNav(page, narrow); } },
  { name: "sidebar-tree", query: "", steps: async (page, narrow) => { await openNav(page, narrow); await tid(page, "sidebar-tree").evaluate((el) => el.scrollIntoView()); } },
  { name: "session-transcript", query: "", steps: async (page, narrow) => { await mock(page, "seedToolRun", "d1-p1-l1-s1"); await openFirstSession(page, narrow); } },
  { name: "session-offline-banner", query: "", steps: async (page, narrow) => { await openFirstSession(page, narrow); await mock(page, "dropConnection"); await tid(page, "session-title").waitFor(); } },
  { name: "session-menu", query: "", steps: async (page, narrow) => { await openFirstSession(page, narrow); await tid(page, "session-menu").click(); } },
  { name: "composer-menu", query: "", steps: async (page, narrow) => { await openFirstSession(page, narrow); await tid(page, "composer-menu").click(); } },
  { name: "turn-queue", query: "", steps: async (page, narrow) => { await openQueue(page, narrow, BUSY, false); } },
  { name: "turn-overdue-held", query: "", steps: async (page, narrow) => { await openQueue(page, narrow, { ...BUSY, stop: "overdue" }, true); } },
  {
    name: "send-now",
    query: "",
    steps: async (page, narrow) => {
      await openQueue(page, narrow, BUSY, true, {
        handed: [{ ...waits(4, "Use the new name in the guide too"), when: "next_pause" }, { ...waits(5, "And in the changelog", "screen.png"), when: "next_pause" }],
        queue: [{ ...WAITING[0]!, unsure: true }, WAITING[1]!, { ...waits(6, "/compact"), between_turns: true }],
      });
      await tid(page, "handed-row").first().waitFor();
    },
  },
  {
    name: "interrupt-dialog",
    query: "",
    steps: async (page, narrow) => {
      await openQueue(page, narrow, BUSY, false, { handed: [], interrupt_and_send: true });
      await tid(page, "queue-more").first().click();
      await page.getByRole("menuitem", { name: "Interrupt and send now", exact: true }).click();
      await tid(page, "queue-interrupt-dialog").waitFor();
    },
  },
  { name: "queue-more", query: "", steps: async (page, narrow) => { await openQueue(page, narrow, BUSY, false, { handed: [] }); if (narrow) await tid(page, "queue-more").first().click(); } },
  { name: "queue-edit", query: "", steps: async (page, narrow) => { await openQueue(page, narrow, BUSY, false); await (await queueControl(page, `Edit message: ${WAITING[1]!.text.slice(0, 40)}…`)).click(); await tid(page, "queue-edit-text").waitFor(); } },
  {
    name: "cut-input-dialog",
    query: "",
    steps: async (page, narrow) => {
      await openFirstSession(page, narrow);
      await mock(page, "askPermission", SESSION, { tool: "Write", input: "const value = 1; // a line of the file the agent wants to write\n".repeat(200), cutAt: 300 });
      await page.getByRole("button", { name: "Show all of it" }).click();
      await tid(page, "permission-full-input").waitFor();
    },
  },
  { name: "composer-chip-menu", query: "", steps: async (page, narrow) => { await openFirstSession(page, narrow); await tid(page, "composer-menu").click(); await tid(page, "composer-menu-model").click(); } },
  { name: "desk", query: "", desk: true, before: (page) => plan(page, 420), steps: async (page) => { await tid(page, "composer-box").waitFor(); } },
  { name: "desk-menu", query: "", desk: true, before: (page) => plan(page, 420), steps: async (page, narrow) => { await openNav(page, narrow); await tid(page, "desk-status-line").waitFor(); } },
  { name: "desk-status-warning", query: "", desk: true, before: (page) => plan(page, 850), steps: async (page, narrow) => { await openNav(page, narrow); await tid(page, "desk-status-line").click(); await tid(page, "desk-status-panel").waitFor(); } },
  { name: "desk-rail", query: "", desk: true, before: (page) => plan(page, 420), steps: async (page, narrow) => { if (!narrow) { await tid(page, "nav-toggle").click(); await tid(page, "desk-status-mark").focus(); await tid(page, "tooltip").waitFor(); } } },
  { name: "sessions-rail", query: "", steps: async (page, narrow) => { if (!narrow) { await tid(page, "nav-toggle").click(); await tid(page, "rail").waitFor(); } } },
  { name: "desk-edit", query: "", desk: true, steps: async (page) => { await tid(page, "desk-menu").click(); await tid(page, "coordinator-edit").click(); await tid(page, "new-coordinator-dialog").waitFor(); } },
  { name: "board-steps", query: "", desk: true, steps: openStepsCard },
  // The coordinator's own settings (#3247), and the question before merges go without approval.
  { name: "coordinator-settings", query: "", desk: true, steps: async (page) => { await tid(page, "desk-menu").click(); await tid(page, "desk-open-settings").click(); await tid(page, "coordinator-settings").waitFor(); } },
  { name: "coordinator-settings-confirm", query: "", desk: true, steps: async (page) => { await tid(page, "desk-menu").click(); await tid(page, "desk-open-settings").click(); await tid(page, "coordinator-approval-not_required").click(); await tid(page, "approval-confirm-projects").waitFor(); } },
  // A task's own settings (#3247): a task in To do, the column a phone's board opens on.
  {
    name: "task-settings",
    query: "",
    desk: true,
    steps: async (page) => {
      await openDeskPart(page, "kanban");
      await pushChange(page, boardTask("a", "todo", 0, { title: "Add the export" }));
      await tid(page, "task-menu-a").click();
      await tid(page, "task-settings-a").click();
      await tid(page, "task-settings-dialog").waitFor();
    },
  },
  {
    name: "board-steps-dialog",
    query: "",
    desk: true,
    steps: async (page, narrow) => {
      await openStepsCard(page, narrow);
      await tid(page, "task-menu-steps").click();
      await tid(page, "task-steps-steps").click();
      await tid(page, "task-step-check/1").waitFor();
    },
  },
  {
    name: "changes-worktree",
    query: "",
    steps: async (page, narrow) => {
      await openNav(page, narrow);
      await tid(page, "sidebar-tree").getByRole("button", { name: "Show changes of feature-2" }).first().click();
      await tid(page, "changes-view").waitFor();
      await tid(page, "changed-file").filter({ hasText: "src/app.ts" }).click();
    },
  },
  { name: "new-session-dialog", query: "", steps: async (page) => { await page.getByRole("button", { name: "New session", exact: true }).first().click(); await tid(page, "new-session-dialog").waitFor(); } },
  { name: "add-project-dialog", query: "", steps: async (page, narrow) => { await openNav(page, narrow); await tid(page, "add-project-action").click(); await tid(page, "add-project-dialog").waitFor(); } },
  { name: "new-worktree-dialog", query: "", steps: async (page, narrow) => { await openNav(page, narrow); await tid(page, "new-worktree-action").first().click(); await tid(page, "new-worktree-dialog").waitFor(); } },
  { name: "project-setup-dialog", query: "", steps: async (page, narrow) => { await openNav(page, narrow); await tid(page, "project-actions").first().click(); await tid(page, "project-setup-action").click(); await tid(page, "project-setup-dialog").waitFor(); } },
  { name: "forget-project-dialog", query: "", steps: async (page, narrow) => { await openNav(page, narrow); await tid(page, "project-actions").first().click(); await tid(page, "forget-project-action").click(); await tid(page, "forget-project-dialog").waitFor(); } },
  { name: "new-session-details", query: "", steps: async (page) => { await openDetails(page); } },
  { name: "select-menu", query: "", steps: async (page) => { await openDetails(page); await tid(page, "new-session-mode-select").click(); } },
  { name: "end-session-dialog", query: "", steps: async (page, narrow) => { await openFirstSession(page, narrow); await tid(page, "session-menu").click(); await tid(page, "end-session-action").click(); await tid(page, "end-session-dialog").waitFor(); } },
  {
    name: "token-use-project",
    query: "",
    steps: async (page) => {
      await openSettingsPage(page);
      await tid(page, "settings-section-projects").click();
      await tid(page, "project-token-use-remote:github.com/acme-org/app").click();
      await tid(page, "token-use-measures").waitFor();
    },
  },
  {
    name: "settings-project-flow",
    query: "",
    steps: async (page) => {
      await openSettingsPage(page);
      await tid(page, "settings-section-projects").click();
      await tid(page, "project-flow-step-build/1").first().waitFor();
      await tid(page, "project-group-flow-remote:github.com/acme-org/app").evaluate((el) => el.scrollIntoView());
    },
  },
  { name: "token-use-coordinator", query: "", desk: true, steps: async (page) => { await tid(page, "desk-menu").click(); await tid(page, "coordinator-token-use").click(); await tid(page, "token-use-measures").waitFor(); } },
  ...["account", "appearance", "projects", "coordinators", "integrations", "tokens"].map((s) => ({
    name: `settings-${s}`,
    query: "",
    steps: async (page: Page) => {
      await openSettingsPage(page);
      await tid(page, "settings-page").waitFor();
      await tid(page, `settings-section-${s}`).click();
      await tid(page, `settings-body-${s}`).waitFor();
    },
  })),
];

export const variants = [
  { scheme: "light", width: 1280, height: 800, label: "wide-light" },
  { scheme: "dark", width: 1280, height: 800, label: "wide-dark" },
  { scheme: "light", width: 390, height: 800, label: "narrow-light" },
  { scheme: "dark", width: 390, height: 800, label: "narrow-dark" },
] as const;

/** Opens `screen`, from "All sessions" or on the desk, in a page that already has its viewport and colour scheme; signs in unless `query` is null. */
export async function openScreen(page: Page, screen: Screen, narrow: boolean): Promise<void> {
  if (screen.query === null) {
    await page.goto("/");
  } else if (screen.desk) {
    await page.goto(`/${screen.query || "?mock-coordinators=alpha,beta"}`);
    await page.getByRole("button", { name: /GitHub/ }).waitFor();
    await screen.before?.(page);
    await page.getByRole("button", { name: /GitHub/ }).click();
    await tid(page, "desk").waitFor();
  } else {
    await page.goto(`/sessions${screen.query}`);
    await page.getByRole("button", { name: /GitHub/ }).click();
    await tid(page, "overview-pane").waitFor();
  }
  await screen.steps(page, narrow);
}
