// #2989 FR-023: the coordinator desk, against the mock. `?mock-coordinators=` seeds running coordinators
// (`coord-1`, ...) that a reload finds again; the mock's sign-in is in memory, so a reload signs in again.
import { expect, test, type Page } from "@playwright/test";
import { openAllSessions, pushChange, signInToDesk } from "./helpers";

const github = (page: Page) => page.getByRole("button", { name: /GitHub/ }).click();
const TWO = "/?mock-coordinators=alpha,beta";

type Row = Record<string, unknown>;
const push = (page: Page, type: string, value: Row) => pushChange(page, { kind: "upsert", entity: { type, value } });
const PROJECT = "remote:github.com/acme-org/app";
const ask = (page: Page, request_id: string, over: Row = {}) =>
  push(page, "question", { request_id, coordinator: "coord-1", asker_session: "u1-s", asker_unit: "u1", subject: `Base ${request_id}?`, body: "main or next", options: ["main", "next"], escalated: true, status: "pending", created_at: 1_700_000_000, ...over });
const worker = (page: Page, unit: string, over: Row = {}) => push(page, "child", { unit, coordinator: "coord-1", project: PROJECT, workspace: ["app"], state: "working", last_activity: 1_700_000_000, prs: [], ready_to_close: false, ...over });
const task = (page: Page, id: string, over: Row = {}) => push(page, "task", { id, coordinator: "coord-1", title: `task ${id}`, project: PROJECT, phase: "todo", phase_since: 1_700_000_000, holds_slot: false, position: 1, ...over });

test.describe("wide", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("the main address opens the last coordinator with a usable composer, and a reload keeps this window's", async ({ page, context }) => {
    await signInToDesk(page, TWO);
    await expect(page).toHaveURL(/\/coordinator\?.*id=coord-1/);
    await expect(page.getByLabel("Prompt")).toBeEditable();
    await page.getByTestId("coordinator-row-beta").click();
    await expect(page.getByTestId("desk-header")).toContainText("beta");

    const other = await context.newPage();
    await signInToDesk(other, TWO);
    await expect(other).toHaveURL(/id=coord-2/);
    await other.getByTestId("coordinator-row-alpha").click();
    await expect(other.getByTestId("desk-header")).toContainText("alpha");

    await page.reload();
    await github(page);
    await expect(page.getByTestId("desk-header")).toContainText("beta");
  });

  test("an unknown id opens the first coordinator", async ({ page }) => {
    await signInToDesk(page, "/coordinator?mock-coordinators=alpha,beta&id=gone");
    await expect(page).toHaveURL(/id=coord-1/);
    await expect(page.getByTestId("desk-header")).toContainText("alpha");
  });

  test("a coordinator created here is selected", async ({ page }) => {
    await signInToDesk(page, TWO);
    await page.getByTestId("new-coordinator-action").click();
    const dialog = page.getByTestId("new-coordinator-dialog");
    await dialog.getByRole("textbox").first().fill("gamma");
    await dialog.getByRole("checkbox").first().click();
    await dialog.getByTestId("new-coordinator-submit").click();
    await expect(page.getByTestId("desk-header")).toContainText("gamma");
    await expect(page.getByTestId("coordinator-row-gamma")).toBeVisible();
  });

  test("with browser storage blocked the first coordinator opens", async ({ page }) => {
    await page.addInitScript(() => {
      for (const name of ["localStorage", "sessionStorage"])
        Object.defineProperty(window, name, {
          get() {
            throw new DOMException("blocked", "SecurityError");
          },
        });
    });
    await signInToDesk(page, TWO);
    await expect(page.getByTestId("desk-header")).toContainText("alpha");
  });

  test("the keyboard shortcuts work on the desk", async ({ page }) => {
    await signInToDesk(page, TWO);
    await page.getByTestId("coordinator-row-alpha").focus();
    await page.keyboard.press("ControlOrMeta+KeyK");
    await expect(page.getByTestId("quick-switcher")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("quick-switcher")).toHaveCount(0);
    await page.getByTestId("coordinator-row-alpha").focus();
    await page.keyboard.press("?");
    await expect(page.getByTestId("shortcut-sheet")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("shortcut-sheet")).toHaveCount(0);
    await page.keyboard.press("Alt+KeyN");
    await expect(page.getByTestId("new-session-dialog")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("new-session-dialog")).toHaveCount(0);
    await page.keyboard.press("Alt+ArrowDown");
    await expect(page).toHaveURL(/\/sessions\?session=/);
  });

  test("answers a question in one press, in view without scrolling; other coordinators' questions raise only their badge", async ({ page }) => {
    await signInToDesk(page, TWO);
    await ask(page, "q1");
    await ask(page, "q2", { created_at: 1_700_000_100 });
    await ask(page, "q3", { coordinator: "coord-2" });
    await expect(page.getByTestId("question-q1")).toBeInViewport({ ratio: 1 });
    await expect(page.getByTestId("needs-you-count")).toHaveText("2");
    await expect(page.getByTestId("coordinator-row-badge-beta")).toHaveText("1");
    await expect(page.getByTestId("question-q3")).toHaveCount(0);
    await expect(page.getByTestId("desk-header")).toContainText("alpha");
    await page.getByTestId("question-q1").getByRole("button", { name: "Answer main" }).click();
    await expect(page.getByTestId("question-q1")).toHaveCount(0);
    await expect(page.getByTestId("needs-you-count")).toHaveText("1");
    await expect(page.getByTestId("coordinator-row-badge-alpha")).toHaveText("1");
    // Answered elsewhere: the card leaves by the feed.
    await ask(page, "q2", { status: "answered", answered_by: { kind: "coordinator" }, answer: "next" });
    await expect(page.getByTestId("question-q2")).toHaveCount(0);
  });

  test("a worker, a queued task and a state from the feed show; a worker's session opens, survives a reload and has a way back", async ({ page }) => {
    await signInToDesk(page, TWO);
    await worker(page, "u1", { state: "ready_for_review" });
    await task(page, "t1", { unit: "u1", phase: "implement", title: "Session header" });
    await task(page, "t2");
    await expect(page.getByTestId("desk-queue-t2")).toContainText("task t2");
    await page.getByTestId("desk-worker-u1").click();
    await expect(page.getByTestId("child-transcript")).toContainText("Session header");
    await page.goBack();
    await expect(page.getByTestId("coordinator-chat")).toBeVisible();
    await page.getByTestId("desk-worker-u1").click();
    await page.getByTestId("child-back").click();
    await expect(page.getByTestId("coordinator-chat")).toBeVisible();
    await page.getByTestId("desk-worker-u1").click();
    await page.reload();
    await github(page);
    await worker(page, "u1");
    await expect(page.getByTestId("child-transcript")).toBeVisible();
    await push(page, "coordinator", { id: "coord-1", name: "alpha", projects: [PROJECT], runtime: { attempts: 1, state: "failed", cause: "session_ended" } });
    await expect(page.getByTestId("coordinator-state")).toHaveText("failed");
  });

  test("the right column scrolls alone under a long question", async ({ page }) => {
    await signInToDesk(page, TWO);
    await ask(page, "q1", { body: "a long line\n".repeat(200) });
    const side = page.getByTestId("desk-side");
    await expect(side).toBeVisible();
    // Not `scrollTo`: react-native-web puts its own on the node.
    await side.evaluate((n) => void (n.scrollTop = n.scrollHeight));
    await expect(page.getByTestId("desk-queue")).toBeInViewport();
    await expect(page.getByLabel("Prompt")).toBeInViewport();
    expect(await page.evaluate(() => document.scrollingElement!.scrollTop)).toBe(0);
  });

  test("All sessions opens a session from the tree, and returns to this window's coordinator", async ({ page, context }) => {
    await signInToDesk(page, TWO);
    await page.getByTestId("coordinator-row-beta").click();
    await expect(page).toHaveURL(/id=coord-2/);
    const entry = await page.getByTestId("all-sessions-entry").innerText();
    const other = await context.newPage();
    await signInToDesk(other, TWO);
    await other.getByTestId("coordinator-row-alpha").click();
    await expect(other).toHaveURL(/id=coord-1/);

    const home = async () => {
      await page.getByTestId("coordinators-destination").click();
      await expect(page.getByTestId("desk-header")).toContainText("beta");
    };
    await openAllSessions(page);
    expect(entry).toMatch(/\d+ sessions?/);
    await home();
    await openAllSessions(page);
    await page.getByTestId("session-row").first().click();
    await expect(page).toHaveURL(/\/sessions\?session=/);
    await home();
  });

  for (const [address, landed] of [
    ["/?session=d1-p1-l1-s1", /\/sessions\?session=d1-p1-l1-s1/],
    ["/?changes=d1-p1-l1", /\/sessions\?changes=d1-p1-l1/],
    ["/?runs=d1-p1-l1", /\/sessions\?runs=d1-p1-l1/],
  ] as const)
    test(`the saved address ${address} still opens its content`, async ({ page }) => {
      await page.goto(address);
      await github(page);
      await expect(page).toHaveURL(landed);
      await expect(page.getByTestId("coordinators-destination")).toBeVisible();
    });

  test("tabs, reorder and cancel on the Board, the menu's edit and remove, and a removal elsewhere", async ({ page }) => {
    await signInToDesk(page, TWO);
    await task(page, "t1");
    await task(page, "t2", { position: 2 });
    await page.getByTestId("coordinator-tab-kanban").click();
    await expect(page.getByTestId("coordinator-board")).toBeVisible();
    await page.getByTestId("task-down-t1").click();
    await expect(page.getByTestId(/^desk-queue-t\d$/).first()).toContainText("task t2");
    await page.getByTestId("task-cancel-t1").click();
    await expect(page.getByTestId("desk-queue-t1")).toHaveCount(0);
    await page.getByTestId("coordinator-tab-children").click();
    await expect(page.getByTestId("coordinator-children")).toBeVisible();
    await page.getByTestId("desk-menu").click();
    await page.getByTestId("coordinator-edit").click();
    await page.getByTestId("new-coordinator-submit").click();
    await expect(page.getByTestId("new-coordinator-dialog")).toHaveCount(0);
    await page.getByTestId("desk-menu").click();
    await page.getByTestId("coordinator-remove").click();
    await page.getByTestId("coordinator-remove-dialog-confirm").click();
    await expect(page.getByTestId("desk-header")).toContainText("beta");
    await expect(page.getByTestId("coordinator-row-alpha")).toHaveCount(0);
    await pushChange(page, { kind: "remove", entity: { type: "coordinator", id: "coord-2" } });
    await expect(page.getByTestId("desk-empty")).toBeVisible();
  });
});
