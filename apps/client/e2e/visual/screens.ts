// The screens the visual regression and the geometry spec cover (#2381 M4). Ported from the M0 audit
// capture (specs/2381-ui-design-rules/audit/capture.mjs), trimmed to the states that differ in
// structure: near-duplicates are dropped (the other five Settings sections, the tool-edge-case and
// long-transcript transcripts, the forget-project dialog, the changes view of a root).
// Kept: sign-in, overview (with and without a daemon), drawer, transcript with tool cards, offline banner,
// session and composer menus, changes of a worktree, the new-session, add-project and new-worktree
// dialogs (both steps of new-session), project setup, the forget and end-session confirmations, a select field's
// menu, Settings account and appearance, the quick switcher. M5 adds a screen here when an area adds one.
import type { Page } from "@playwright/test";

export interface Screen {
  name: string;
  /** Extra query for the mock build; `null` = not signed in. */
  query: string | null;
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
const openQueue = async (page: Page, narrow: boolean, turn: object, hold: boolean) => {
  await openFirstSession(page, narrow);
  await mock(page, "setSessionInput", SESSION, { turn, hold, queue: WAITING });
  await tid(page, "queue-card").waitFor();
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
  { name: "drawer-open", query: "", steps: async (page, narrow) => { await openNav(page, narrow); } },
  { name: "sidebar-tree", query: "", steps: async (page, narrow) => { await openNav(page, narrow); await tid(page, "sidebar-tree").evaluate((el) => el.scrollIntoView()); } },
  { name: "session-transcript", query: "", steps: async (page, narrow) => { await mock(page, "seedToolRun", "d1-p1-l1-s1"); await openFirstSession(page, narrow); } },
  { name: "session-offline-banner", query: "", steps: async (page, narrow) => { await openFirstSession(page, narrow); await mock(page, "dropConnection"); await tid(page, "session-title").waitFor(); } },
  { name: "session-menu", query: "", steps: async (page, narrow) => { await openFirstSession(page, narrow); await tid(page, "session-menu").click(); } },
  { name: "turn-queue", query: "", steps: async (page, narrow) => { await openQueue(page, narrow, BUSY, false); } },
  { name: "turn-overdue-held", query: "", steps: async (page, narrow) => { await openQueue(page, narrow, { ...BUSY, stop: "overdue" }, true); } },
  { name: "queue-edit", query: "", steps: async (page, narrow) => { await openQueue(page, narrow, BUSY, false); await page.getByRole("button", { name: /^Edit message: A message/ }).click(); await tid(page, "queue-edit-text").waitFor(); } },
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
  { name: "composer-chip-menu", query: "", steps: async (page, narrow) => { await openFirstSession(page, narrow); await tid(page, "model-chip").click(); } },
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
  ...["account", "appearance"].map((s) => ({
    name: `settings-${s}`,
    query: "",
    steps: async (page: Page) => {
      await tid(page, "settings-open").click();
      await tid(page, "settings-page").waitFor();
      await tid(page, `settings-section-${s}`).click();
      await tid(page, `settings-body-${s}`).waitFor();
    },
  })),
  { name: "quick-switcher", query: "", steps: async (page) => { await page.keyboard.press("Control+k"); await tid(page, "quick-switcher").waitFor(); } },
];

export const variants = [
  { scheme: "light", width: 1280, height: 800, label: "wide-light" },
  { scheme: "dark", width: 1280, height: 800, label: "wide-dark" },
  { scheme: "light", width: 390, height: 800, label: "narrow-light" },
  { scheme: "dark", width: 390, height: 800, label: "narrow-dark" },
] as const;

/** Opens `screen`, from "All sessions", in a page that already has its viewport and colour scheme; signs in unless `query` is null. */
export async function openScreen(page: Page, screen: Screen, narrow: boolean): Promise<void> {
  if (screen.query === null) {
    await page.goto("/");
  } else {
    await page.goto(`/sessions${screen.query}`);
    await page.getByRole("button", { name: /GitHub/ }).click();
    await tid(page, "overview-pane").waitFor();
  }
  await screen.steps(page, narrow);
}
