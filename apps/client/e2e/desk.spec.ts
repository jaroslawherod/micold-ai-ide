// #2989 FR-023: the coordinator desk, wide, on a phone and between, against the mock. `?mock-coordinators=` seeds running coordinators
// (`coord-1`, ...) that a reload finds again; the mock's sign-in is in memory, so a reload signs in again.
import { expect, test, type Page } from "@playwright/test";
import { openAllSessions, openDeskPart, pushChange, signInToDesk, taskAction, withCoordinatorSettings, withDetails } from "./helpers";

/** A started coordinator: its own word, or its conversation's run state (3069 FR-023). */
const RUNNING = /^(running|Running|Idle)$/;

const github = (page: Page) => page.getByRole("button", { name: /GitHub/ }).click();
const TWO = "/?mock-coordinators=alpha,beta";

type Row = Record<string, unknown>;
const push = (page: Page, type: string, value: Row) => pushChange(page, { kind: "upsert", entity: { type, value } });
const PROJECT = "remote:github.com/acme-org/app";
const ask = (page: Page, request_id: string, over: Row = {}) =>
  push(page, "question", { request_id, coordinator: "coord-1", asker_session: "u1-s", asker_unit: "u1", subject: `Base ${request_id}?`, body: "main or next", options: ["main", "next"], escalated: true, status: "pending", created_at: 1_700_000_000, ...over });
const worker = (page: Page, unit: string, over: Row = {}) => push(page, "child", { unit, coordinator: "coord-1", project: PROJECT, workspace: ["app"], state: "working", last_activity: 1_700_000_000, prs: [], ready_to_close: false, ...over });
const task = (page: Page, id: string, over: Row = {}) => push(page, "task", { id, coordinator: "coord-1", title: `task ${id}`, project: PROJECT, phase: "todo", phase_since: 1_700_000_000, holds_slot: false, position: 1, ...over });
/** Presses q1's "main" just after someone else answered it: both in one turn of the page, so that the press
 * lands before the feed's answer is drawn. */
const answeredFirst = (page: Page, answer = "next") =>
  page
    .getByTestId("question-q1")
    .getByRole("button", { name: "Answer main" })
    .evaluate((button, answer) => {
      const mock = (globalThis as unknown as { __micoldMock: { pushChange(c: unknown): void } }).__micoldMock;
      const value = { request_id: "q1", coordinator: "coord-1", asker_session: "u1-s", asker_unit: "u1", subject: "Base q1?", body: "", options: ["main", "next"], escalated: true, status: "answered", answered_by: { kind: "user", name: "Ola" }, answer, created_at: 1_700_000_000 };
      mock.pushChange({ kind: "upsert", entity: { type: "question", value } });
      (button as HTMLElement).click();
    }, answer);

/** A worker whose pod only the user can decide about: the one kind the coordinator's column lists (#3524). */
const KEPT = { pod: { state: "kept", without_pod: { since: 1_700_000_000 } } };

test.describe("wide", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("the main address opens the last coordinator with a usable composer, and a reload keeps this window's", async ({ page, context }) => {
    await signInToDesk(page, TWO);
    await expect(page).toHaveURL(/\/coordinator\?.*id=coord-1/);
    await expect(page.getByLabel("Prompt")).toBeEditable();
    await page.getByTestId("coordinator-row-beta").click();
    await expect(page.getByTestId("coordinator-name")).toContainText("beta");

    const other = await context.newPage();
    await signInToDesk(other, TWO);
    await expect(other).toHaveURL(/id=coord-2/);
    await other.getByTestId("coordinator-row-alpha").click();
    await expect(other.getByTestId("coordinator-name")).toContainText("alpha");

    await page.reload();
    await github(page);
    await expect(page.getByTestId("coordinator-name")).toContainText("beta");
  });

  test("an unknown id opens the first coordinator", async ({ page }) => {
    await signInToDesk(page, "/coordinator?mock-coordinators=alpha,beta&id=gone");
    await expect(page).toHaveURL(/id=coord-1/);
    await expect(page.getByTestId("coordinator-name")).toContainText("alpha");
  });

  test("a coordinator created here is selected", async ({ page }) => {
    await signInToDesk(page, TWO);
    await page.getByTestId("new-coordinator-action").click();
    const dialog = page.getByTestId("new-coordinator-dialog");
    await dialog.getByRole("textbox").first().fill("gamma");
    await dialog.getByRole("checkbox").first().click();
    await dialog.getByTestId("new-coordinator-submit").click();
    await expect(page.getByTestId("coordinator-name")).toContainText("gamma");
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
    await expect(page.getByTestId("coordinator-name")).toContainText("alpha");
  });

  test("the keyboard shortcuts work on the desk", async ({ page }) => {
    await signInToDesk(page, TWO);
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
    await expect(page.getByTestId("coordinator-name")).toContainText("alpha");
    await page.getByTestId("question-q1").getByRole("button", { name: "Answer main" }).click();
    await expect(page.getByTestId("question-q1")).toHaveCount(0);
    await expect(page.getByTestId("needs-you-count")).toHaveText("1");
    await expect(page.getByTestId("coordinator-row-badge-alpha")).toHaveText("1");
    // Answered elsewhere: the card leaves by the feed.
    await ask(page, "q2", { status: "answered", answered_by: { kind: "coordinator" }, answer: "next" });
    await expect(page.getByTestId("question-q2")).toHaveCount(0);
  });

  test("an answer that comes second says who answered first", async ({ page }) => {
    await signInToDesk(page, TWO);
    await ask(page, "q1");
    await answeredFirst(page);
    await expect(page.getByTestId("question-answered-q1")).toContainText("Ola");
    await expect(page.getByTestId("question-failure-q1")).toBeVisible();
    await expect(page.getByTestId("needs-you-count")).toHaveCount(0);
    await page.getByTestId("question-seen-q1").click();
    await expect(page.getByTestId("question-q1")).toHaveCount(0);
  });

  test("a worker, a queued task and a state from the feed show; a worker's session opens, survives a reload and has a way back", async ({ page }) => {
    await signInToDesk(page, TWO);
    await worker(page, "u1", { state: "ready_for_review" });
    await task(page, "t1", { unit: "u1", phase: "implement", title: "Session header" });
    await task(page, "t2");
    // Neither is at the side: it holds what needs the user, here a worker whose pod only they can decide about.
    await expect(page.getByTestId("desk-side")).not.toContainText("task t2");
    await expect(page.getByTestId("desk-worker-u1")).toHaveCount(0);
    await worker(page, "u1", { state: "ready_for_review", ...KEPT });
    await page.getByTestId("desk-worker-u1").click();
    await expect(page.getByTestId("child-transcript")).toBeVisible();
    await expect(page.getByTestId("worker-title")).toHaveText("Session header");
    await page.goBack();
    await expect(page.getByTestId("coordinator-chat")).toBeVisible();
    await page.getByTestId("desk-worker-u1").click();
    await page.getByTestId("child-back").click();
    await expect(page.getByTestId("coordinator-chat")).toBeVisible();
    await page.getByTestId("desk-worker-u1").click();
    // The address follows the press a moment later: a reload before it would open the chat.
    await expect(page).toHaveURL(/worker=u1/);
    await page.reload();
    await github(page);
    await worker(page, "u1");
    await expect(page.getByTestId("child-transcript")).toBeVisible();
    await push(page, "coordinator", { id: "coord-1", name: "alpha", projects: [PROJECT], runtime: { attempts: 1, state: "failed", cause: "session_ended" } });
    // The bar shows the worker's state here (3069 FR-023); the list says the coordinator's.
    await expect(page.getByTestId("coordinator-row-alpha")).toContainText("failed");
  });

  test("the right column scrolls alone under a long question", async ({ page }) => {
    await signInToDesk(page, TWO);
    await ask(page, "q1", { body: "a long line\n".repeat(200) });
    const side = page.getByTestId("desk-side");
    await expect(side).toBeVisible();
    // Not `scrollTo`: react-native-web puts its own on the node.
    await side.evaluate((n) => void (n.scrollTop = n.scrollHeight));
    expect(await side.evaluate((n) => n.scrollTop)).toBeGreaterThan(0);
    await expect(page.getByLabel("Prompt")).toBeInViewport();
    expect(await page.evaluate(() => document.scrollingElement!.scrollTop)).toBe(0);
  });

  test("the right column is resized by its edge, keeps the width, and a long question reflows", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await signInToDesk(page, TWO);
    const column = page.getByTestId("desk-side-column");
    const width = async () => Math.round((await column.boundingBox())!.width);
    await expect.poll(width).toBe(340);
    const handle = page.getByTestId("desk-side-resize");
    const grab = async (by: number) => {
      const box = (await handle.boundingBox())!;
      const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
      await page.mouse.move(x, y);
      await page.mouse.down();
      await page.mouse.move(x + by, y, { steps: 5 });
      await page.mouse.up();
    };
    await grab(-200);
    await expect.poll(width).toBe(540);
    // The mock forgets the sign-in with the page; the browser keeps the width.
    await signInToDesk(page, TWO);
    await expect.poll(width).toBe(540);
    await ask(page, "q1", { body: `${"a long question ".repeat(40)}${"unbroken".repeat(40)}` });
    await handle.press("Home");
    await expect.poll(width).toBe(280);
    const side = page.getByTestId("desk-side");
    await expect(side).toContainText("a long question");
    expect(await side.evaluate((n) => n.scrollWidth <= n.clientWidth)).toBe(true);
    await handle.dblclick();
    await expect.poll(width).toBe(340);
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
      await expect(page.getByTestId("coordinator-name")).toContainText("beta");
    };
    await openAllSessions(page);
    // The entry's two numbers are the Overview's.
    const [, total, waiting] = /(\d+) sessions? · (\d+) waits? for you/.exec(entry)!.map(Number);
    await expect(page.getByTestId("overview-session")).toHaveCount(total!);
    await expect(page.getByTestId("session-filter-needs-you")).toHaveText(`Needs you ${waiting}`);
    await home();
    await openAllSessions(page);
    await page.getByTestId("session-row").first().click();
    await expect(page).toHaveURL(/\/sessions\?session=/);
    await home();
    // From the Overview, and back from its session, from Changes and from Runs.
    await openAllSessions(page);
    await page.getByTestId("overview-session").first().click();
    await expect(page).toHaveURL(/\/sessions\?session=/);
    await home();
    await openAllSessions(page);
    await page.getByTestId("sidebar-tree").getByRole("button", { name: "Show changes of feature-2" }).first().click();
    await expect(page.getByTestId("changes-view")).toBeVisible();
    await home();
    await openAllSessions(page);
    await page.getByTestId("card-runs").first().click();
    await expect(page.getByTestId("runs-view")).toBeVisible();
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
    await (await taskAction(page, "t1", "down")).click();
    await page.getByTestId("desk-menu").click();
    await page.getByTestId("desk-open-queue").click();
    await expect(page.getByTestId(/^desk-queue-t\d$/).first()).toContainText("task t2");
    await page.getByTestId("desk-view-back").click();
    await (await taskAction(page, "t1", "cancel")).click();
    await page.getByTestId("desk-menu").click();
    await page.getByTestId("desk-open-queue").click();
    await expect(page.getByTestId("desk-queue-t1")).toHaveCount(0);
    await page.getByTestId("desk-view-back").click();
    await page.getByTestId("coordinator-tab-children").click();
    await expect(page.getByTestId("coordinator-children")).toBeVisible();
    await page.getByTestId("desk-menu").click();
    await page.getByTestId("coordinator-edit").click();
    await page.getByTestId("new-coordinator-submit").click();
    await expect(page.getByTestId("new-coordinator-dialog")).toHaveCount(0);
    await page.getByTestId("desk-menu").click();
    await page.getByTestId("coordinator-remove").click();
    await page.getByTestId("coordinator-remove-dialog-confirm").click();
    await expect(page.getByTestId("coordinator-name")).toContainText("beta");
    await expect(page.getByTestId("coordinator-row-alpha")).toHaveCount(0);
    await pushChange(page, { kind: "remove", entity: { type: "coordinator", id: "coord-2" } });
    await expect(page.getByTestId("desk-empty")).toBeVisible();
  });

  test("a removal shows the work it takes and asks again before it takes it", async ({ page }) => {
    await signInToDesk(page, TWO);
    const unsaved = { read: "read", repositories: [{ label: "app", files: [{ path: "src/a.rs", state: "changed" }], files_total: 1, commits: [], commits_total: 0, stashes: [], stashes_total: 0 }] };
    await worker(page, "u1", { state: "done", pod: { state: "kept", unsaved, can_discard: true } });
    await page.getByTestId("desk-menu").click();
    await page.getByTestId("coordinator-remove").click();
    await page.getByTestId("coordinator-remove-dialog-confirm").click();
    await expect(page.getByTestId("remove-loss-u1")).toContainText("src/a.rs");
    await expect(page.getByTestId("coordinator-row-alpha")).toBeVisible();
    await page.getByTestId("coordinator-remove-dialog-confirm").click();
    await expect(page.getByTestId("coordinator-name")).toContainText("beta");
  });

  test("with no coordinators the desk offers to create one, and All sessions", async ({ page }) => {
    await signInToDesk(page);
    await expect(page.getByTestId("desk-empty")).toBeVisible();
    await expect(page.getByTestId("all-sessions-entry")).toBeVisible();
    await page.getByTestId("desk-empty-new").click();
    const dialog = page.getByTestId("new-coordinator-dialog");
    await dialog.getByRole("textbox").first().fill("first");
    await dialog.getByRole("checkbox").first().click();
    await dialog.getByTestId("new-coordinator-submit").click();
    await expect(page.getByTestId("coordinator-name")).toContainText("first");
  });

  test("a failed coordinator is started again in place, and its chat comes without a reload", async ({ page }) => {
    await signInToDesk(page, TWO);
    const state = (runtime: Row) => push(page, "coordinator", { id: "coord-1", name: "alpha", projects: [PROJECT], runtime });
    await state({ attempts: 1, state: "failed", cause: "session_ended" });
    const panel = page.getByTestId("coordinator-composer-disabled");
    await expect(panel).toContainText("its session ended");
    await expect(page.getByLabel("Prompt", { exact: true })).toHaveCount(0);
    await page.getByTestId("desk-start").click();
    await expect(page.getByTestId("desk-start")).toHaveCount(0);
    await state({ attempts: 1, state: "starting" });
    await expect(panel).toContainText("starting");
    await expect(page.getByTestId("desk-progress")).toBeVisible();
    await state({ attempts: 1, state: "running", session: "d1-p1-l1-s1" });
    await expect(page.getByLabel("Prompt", { exact: true })).toBeEditable();
    await expect(panel).toHaveCount(0);
  });

  test("a lost connection shows the banner over the last data, and no empty state", async ({ page }) => {
    await signInToDesk(page, TWO);
    await ask(page, "q1");
    await page.evaluate(() => (globalThis as unknown as { __micoldMock: { dropConnection(): void } }).__micoldMock.dropConnection());
    await expect(page.getByTestId("connection-banner")).toBeVisible();
    await expect(page.getByTestId("coordinator-row-alpha")).toBeVisible();
    await expect(page.getByTestId("question-q1")).toBeVisible();
    await expect(page.getByTestId("desk-empty")).toHaveCount(0);
    await expect(page.getByTestId("desk-loading")).toHaveCount(0);
  });
});

const top = async (page: Page, id: string) => (await page.getByTestId(id).boundingBox())!.y;
const prompt = (page: Page) => page.getByLabel("Prompt", { exact: true });
const fits = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);

test.describe("phone", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test("one column in order; the first item is in view, the next comes after an answer", async ({ page }) => {
    await signInToDesk(page, TWO);
    await expect(page.getByTestId("desk-item-area")).toHaveCount(0);
    await ask(page, "q1");
    await ask(page, "q2", { created_at: 1_700_000_100 });
    await worker(page, "u1");
    await worker(page, "u2", { state: "ready_for_review" });
    await expect(page.getByTestId("coordinator-name")).toContainText("alpha");
    await expect(page.getByTestId("coordinator-state")).toHaveAccessibleName(RUNNING);
    await expect(page.getByTestId("desk-needs-badge")).toHaveText("2");
    await expect(page.getByTestId("desk-workers-summary")).toContainText("2 workers");
    await expect(page.getByTestId("desk-workers-summary")).toContainText("1 ready for review · 1 working");
    await expect(page.getByTestId("question-q1")).toBeInViewport({ ratio: 1 });
    await expect(page.getByTestId("question-q2")).toHaveCount(0);
    await expect(page.getByTestId("needs-you-position")).toContainText("1 of 2");
    const order = [];
    for (const id of ["coordinator-name", "needs-you-position", "desk-item-area", "desk-workers-summary", "coordinator-chat"]) order.push(await top(page, id));
    expect(order).toEqual([...order].sort((a, b) => a - b));
    await expect(prompt(page)).toBeInViewport({ ratio: 1 });
    await page.getByTestId("question-q1").getByRole("button", { name: "Answer main" }).click();
    await expect(page.getByTestId("question-q2")).toBeInViewport({ ratio: 1 });
    await expect(page.getByTestId("needs-you-position")).toContainText("1 of 1");
    await page.getByTestId("question-q2").getByRole("button", { name: "Answer next" }).click();
    await expect(page.getByTestId("desk-item-area")).toHaveCount(0);
    await expect(page.getByTestId("desk-needs-badge")).toHaveCount(0);
    expect(await fits(page)).toBe(true);
  });

  test("the mark, the badge, the summary and each menu entry open their view, which its control and Back leave", async ({ page }) => {
    await signInToDesk(page, TWO);
    await ask(page, "q1");
    await worker(page, "u1");
    await task(page, "t1");
    const menu = (item: string) => async () => {
      await page.getByTestId("desk-menu").click();
      await page.getByTestId(item).click();
    };
    const ways: [() => Promise<void>, string, RegExp][] = [
      [() => page.getByTestId("needs-you-position").click(), "coordinator-needs-you", /view=needs/],
      [() => page.getByTestId("desk-needs-badge").click(), "coordinator-needs-you", /view=needs/],
      [() => page.getByTestId("desk-workers-summary").click(), "coordinator-children", /view=workers/],
      [menu("desk-open-needs"), "coordinator-needs-you", /view=needs/],
      [menu("desk-open-board"), "coordinator-board", /view=board/],
      [menu("desk-open-workers"), "coordinator-children", /view=workers/],
      [menu("desk-open-queue"), "desk-queue", /view=queue/],
    ];
    for (const [at, [open, content, address]] of ways.entries()) {
      await open();
      await expect(page.getByTestId(content)).toBeVisible();
      await expect(page).toHaveURL(address);
      expect(await fits(page), content).toBe(true);
      if (at % 2) await page.goBack();
      else await page.getByTestId("desk-view-back").click();
      await expect(page.getByTestId("coordinator-chat")).toBeVisible();
      await expect(page).not.toHaveURL(/view=/);
    }
    await page.getByTestId("desk-menu").click();
    for (const item of ["coordinator-edit", "coordinator-remove"]) await expect(page.getByTestId(item)).toBeVisible();
    await page.keyboard.press("Escape");
    await push(page, "coordinator", { id: "coord-1", name: "alpha", projects: [PROJECT], runtime: { attempts: 0, state: "not_started" } });
    await page.getByTestId("desk-menu").click();
    await expect(page.getByTestId("coordinator-start")).toBeVisible();
  });

  test("the menu switches the coordinator, and reaches a session in three presses", async ({ page }) => {
    await signInToDesk(page, TWO);
    await page.getByTestId("nav-toggle").click();
    await expect(page.getByTestId("new-coordinator-action")).toBeVisible();
    await page.getByTestId("coordinator-row-beta").click();
    await expect(page.getByTestId("coordinator-name")).toContainText("beta");
    await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
    await expect(page).toHaveURL(/id=coord-2/);
    await page.reload();
    await github(page);
    await expect(page.getByTestId("coordinator-name")).toContainText("beta");
    await page.getByTestId("nav-toggle").click();
    await page.getByTestId("all-sessions-entry").click();
    await page.getByTestId("overview-session").first().click();
    await expect(page).toHaveURL(/\/sessions\?session=/);
    // Back: the Overview, then the desk without the drawer it was left by.
    await page.goBack();
    await expect(page.getByTestId("overview-pane")).toBeVisible();
    await page.goBack();
    await expect(page.getByTestId("coordinator-name")).toContainText("beta");
    await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
  });
});

const LONG = { body: "a long line of the question that wraps on a small screen\n".repeat(40), options: Array.from({ length: 12 }, (_, n) => `option ${n}`) };

for (const [width, height] of [[375, 667], [390, 844], [600, 844]] as const)
  test(`a long question at ${width}x${height} scrolls in its area and leaves the composer in view`, async ({ page }) => {
    await page.addInitScript(() => window.localStorage.setItem("micold.drawer.width", "480"));
    await page.setViewportSize({ width, height });
    await signInToDesk(page, TWO);
    await ask(page, "q1", LONG);
    await worker(page, "u1");
    expect((await page.getByTestId("content-pane").boundingBox())!.width).toBeGreaterThanOrEqual(360);
    const area = page.getByTestId("desk-item-area");
    expect((await area.boundingBox())!.height).toBeLessThanOrEqual(height * 0.35 + 1);
    await expect(page.getByTestId("composer-box")).toBeInViewport({ ratio: 1 });
    for (const part of [prompt(page), page.getByTestId("composer-send")]) await expect(part).toBeInViewport({ ratio: 1 });
    await area.evaluate((n) => void (n.scrollTop = n.scrollHeight));
    await expect(page.getByRole("button", { name: "Answer option 11" })).toBeInViewport({ ratio: 1 });
    await expect(page.getByTestId("composer-box")).toBeInViewport({ ratio: 1 });
    expect(await fits(page)).toBe(true);
    await page.getByRole("button", { name: "Answer option 11" }).click();
    await expect(area).toHaveCount(0);
  });

// #2811 on the desk: FR-002, FR-005, FR-008. The settings view's pickers stay in reach on a phone.
for (const [width, height] of [[375, 667], [1440, 900]] as const)
  test(`the details panel and the settings view say what the coordinator and new workers run on, at ${width}x${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await signInToDesk(page, TWO);
    const own = page.getByTestId("coordinator-choices");
    const workers = async (model: string, effort: string) => {
      for (const [picker, text] of [["model", `Model: ${model}`], ["effort", `Effort: ${effort}`]] as const) {
        const chip = page.getByTestId(`coordinator-settings-worker-${picker}`);
        await chip.scrollIntoViewIfNeeded();
        await expect(chip).toHaveText(text);
        await expect(chip).toBeInViewport({ ratio: 1 });
      }
    };
    await withDetails(page, () => expect(own).toBeInViewport({ ratio: 1 }));
    await withCoordinatorSettings(page, () => workers("Default", "Default"));
    await withCoordinatorSettings(page, async () => {
      for (const [picker, value] of [["model", "opus"], ["effort", "high"]] as const) {
        await page.getByTestId(`coordinator-settings-worker-${picker}`).click();
        await page.getByTestId(`coordinator-settings-worker-${picker}-${value}`).click();
      }
      await workers("Opus", "High");
    });
    expect(await fits(page)).toBe(true);
    await page.screenshot({ path: `e2e/screenshots-out/desk-choices-${width}.png` });
  });

test("between the phone and the wide desk: tabs, and the first item above the chat", async ({ page }) => {
  await page.setViewportSize({ width: 1024, height: 800 });
  await signInToDesk(page, TWO);
  await ask(page, "q1");
  await ask(page, "q2", { created_at: 1_700_000_100 });
  await worker(page, "u1");
  await expect(page.getByTestId("desk-side")).toHaveCount(0);
  await expect(page.getByTestId("question-q1")).toBeInViewport({ ratio: 1 });
  await page.getByTestId("desk-needs-badge").click();
  await expect(page.getByTestId("question-q2")).toBeVisible();
  await page.goBack();
  await page.getByTestId("desk-menu").click();
  await expect(page.getByTestId("desk-open-board")).toHaveCount(0);
  await page.getByTestId("desk-open-queue").click();
  await expect(page.getByTestId("desk-queue-empty")).toBeVisible();
  await page.getByTestId("coordinator-tab-kanban").click();
  await expect(page.getByTestId("coordinator-board")).toBeVisible();
  await page.getByTestId("coordinator-tab-chat").click();
  await page.getByTestId("desk-workers-summary").click();
  await expect(page.getByTestId("coordinator-children")).toBeVisible();
  expect(await fits(page)).toBe(true);
});

// The router mounts the desk afresh for each history entry, which a component test's router does not.
test.describe("what an opened drawer, view or worker keeps", () => {
  const type = (page: Page, text: string) => prompt(page).fill(text);

  test("the chat's half-typed message stays through a press on its own row, a worker and a visit to another coordinator", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await signInToDesk(page, TWO);
    await expect(page).toHaveURL(/id=coord-1/);
    await worker(page, "u1", KEPT);
    await type(page, "a long goal");
    const entries = await page.evaluate(() => window.history.length);
    await page.getByTestId("coordinator-row-alpha").click();
    await expect(prompt(page)).toHaveValue("a long goal");
    expect(await page.evaluate(() => window.history.length)).toBe(entries);
    await page.getByTestId("desk-worker-u1").click();
    await expect(page.getByTestId("child-transcript")).toBeVisible();
    await page.getByTestId("child-back").click();
    await expect(prompt(page)).toHaveValue("a long goal");
    await page.getByTestId("coordinator-row-beta").click();
    await expect(page.getByTestId("coordinator-name")).toContainText("beta");
    await page.getByTestId("coordinator-row-alpha").click();
    await expect(page.getByTestId("coordinator-name")).toContainText("alpha");
    await expect(prompt(page)).toHaveValue("a long goal");
  });

  test("the phone's drawer and a view keep it too, and a press on the shown coordinator closes the drawer", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await signInToDesk(page, TWO);
    await type(page, "a long goal");
    await page.getByTestId("nav-toggle").click();
    await expect(page.getByTestId("modal-drawer")).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
    await expect(prompt(page)).toHaveValue("a long goal");
    await page.getByTestId("nav-toggle").click();
    await page.getByTestId("coordinator-row-alpha").click();
    await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
    await expect(page).not.toHaveURL(/drawer/);
    await page.getByTestId("desk-menu").click();
    await page.getByTestId("desk-open-queue").click();
    await page.getByTestId("desk-view-back").click();
    await expect(prompt(page)).toHaveValue("a long goal");
  });

  test("a half-typed answer stays when a worker opens", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await signInToDesk(page, TWO);
    await ask(page, "q1", { options: ["main"], user_only: true });
    await worker(page, "u1", KEPT);
    await page.getByTestId("question-own-q1").click();
    const answer = page.getByTestId("question-q1").getByRole("textbox", { name: "Your answer" });
    await answer.fill("my answer");
    await page.getByTestId("desk-worker-u1").click();
    await expect(page.getByTestId("child-transcript")).toBeVisible();
    // A worker's column holds its steps and actions; the answer is there again one level up.
    await expect(page.getByTestId("desk-steps")).toBeVisible();
    await expect(page.getByTestId("desk-actions")).toBeVisible();
    await page.getByTestId("child-back").click();
    await expect(answer).toHaveValue("my answer");
  });
});

for (const [width, height] of [[390, 844], [1024, 800], [1440, 900]] as const)
  test(`"Go to its question" brings the question into view with the keyboard on it at ${width}x${height}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await signInToDesk(page, TWO);
    for (let n = 1; n <= 6; n++) await ask(page, `q${n}`, { created_at: 1_700_000_000 + n, body: "a line of it\n".repeat(8) });
    await worker(page, "u1", { state: "waiting_on_user", question: "q6" });
    await openDeskPart(page, "children");
    await page.getByTestId("child-question-u1").click();
    await expect(page.getByTestId("question-q6")).toBeFocused();
    await expect(page.getByTestId("question-q6")).toBeInViewport({ ratio: 0.9 });
  });

test("a question once gone to does not take the keyboard when the column comes back (3069 M2 review)", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signInToDesk(page, TWO);
  await ask(page, "q1");
  await worker(page, "u1", { state: "waiting_on_user", question: "q1" });
  await openDeskPart(page, "children");
  await page.getByTestId("child-question-u1").click();
  await expect(page.getByTestId("question-q1")).toBeFocused();
  await page.getByTestId("coordinator-tab-kanban").click();
  await expect(page.getByTestId("desk-side")).toHaveCount(0);
  await page.getByTestId("coordinator-tab-chat").click();
  await expect(page.getByTestId("question-q1")).toBeVisible();
  await expect(page.getByTestId("coordinator-tab-chat")).toBeFocused();
});

test("on a phone an answer that comes second leaves the place to the next question, and goes once seen", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await signInToDesk(page, TWO);
  await ask(page, "q1");
  await ask(page, "q2", { created_at: 1_700_000_100 });
  await expect(page.getByTestId("question-q1")).toBeVisible();
  await answeredFirst(page);
  await expect(page.getByTestId("question-q2")).toBeInViewport({ ratio: 1 });
  await expect(page.getByTestId("needs-you-position")).toContainText("1 of 1");
  await expect(page.getByTestId("question-answered-q1")).toContainText("Ola");
  // Who answered first is in view although q1's card is behind q2's.
  await expect(page.getByTestId("desk-answered-first")).toContainText("Ola");
  await expect(page.getByTestId("desk-answered-first")).toBeInViewport({ ratio: 1 });
  await page.getByTestId("question-seen-q1").click();
  await expect(page.getByTestId("desk-answered-first")).toHaveCount(0);
  await expect(page.getByTestId("question-q1")).toHaveCount(0);
  await expect(page.getByTestId("question-q2")).toBeVisible();
});

test("the desk notifies of a session that needs the user while the page is hidden", async ({ page }) => {
  await page.addInitScript(() => {
    const shown: string[] = [];
    Object.assign(window, { __shown: shown });
    window.Notification = class {
      static permission = "granted";
      constructor(title: string) {
        shown.push(title);
      }
    } as unknown as typeof Notification;
    Object.defineProperty(document, "visibilityState", { get: () => "hidden" });
  });
  await signInToDesk(page, TWO);
  await expect(prompt(page)).toBeVisible();
  await push(page, "session", { id: "d1-p1-l1-s2", locationId: "d1-p1-l1", name: "s2", kind: "structured", state: "working", attention: true });
  await expect.poll(() => page.evaluate(() => (window as unknown as { __shown: string[] }).__shown)).toEqual(["A session needs you"]);
});

test("a press on a question's notification opens its coordinator's desk", async ({ page }) => {
  await page.addInitScript(() => {
    const shown: { onclick: (() => void) | null }[] = [];
    Object.assign(window, { __shown: shown });
    window.Notification = class {
      static permission = "granted";
      onclick: (() => void) | null = null;
      constructor() {
        shown.push(this);
      }
    } as unknown as typeof Notification;
    Object.defineProperty(document, "visibilityState", { get: () => "hidden" });
  });
  await signInToDesk(page, TWO);
  await expect(prompt(page)).toBeVisible();
  await ask(page, "q1", { coordinator: "coord-2" });
  const shown = () => page.evaluate(() => (window as unknown as { __shown: unknown[] }).__shown.length);
  await expect.poll(shown).toBe(1);
  await page.evaluate(() => (window as unknown as { __shown: { onclick(): void }[] }).__shown[0]!.onclick());
  await expect(page).toHaveURL(/\/coordinator\?(.*&)?id=coord-2(&|$)/);
  await expect(page.getByTestId("question-q1")).toBeVisible();
});

test("the session header's back arrow leads to the Overview after a visit to the desk", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signInToDesk(page, TWO);
  await openAllSessions(page);
  await page.getByTestId("session-row").first().click();
  await expect(page).toHaveURL(/\/sessions\?session=/);
  await page.getByTestId("coordinators-destination").click();
  await expect(page.getByTestId("coordinator-name")).toBeVisible();
  await page.getByTestId("coordinator-row-alpha").focus();
  await page.keyboard.press("Alt+ArrowDown");
  await expect(page).toHaveURL(/\/sessions\?session=/);
  await page.getByTestId("session-back").click();
  await expect(page.getByTestId("overview-session").first()).toBeVisible();
  await expect(page).toHaveURL(/\/sessions(\?(?!.*session=).*)?$/);
});

test("on a phone a long answer given first leaves the next question its place", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await signInToDesk(page, TWO);
  await ask(page, "q1");
  await ask(page, "q2", { created_at: 1_700_000_100 });
  await expect(page.getByTestId("question-q1")).toBeVisible();
  await answeredFirst(page, "a long answer line\n".repeat(60));
  await expect(page.getByTestId("desk-answered-first")).toBeInViewport({ ratio: 1 });
  await expect(page.getByTestId("question-q2")).toBeInViewport();
});

// #3001 (contracts/ui.md *Height*): under a waiting question the chat's queue gives way first, then the question;
// a line of the conversation and the composer never do.
for (const [width, height] of [[390, 667], [390, 844]] as const)
  for (const shown of ["folded", "open", "overdue", "stopped"] as const)
    test(`waiting messages (${shown}) under a long question at ${width}x${height} leave the conversation and the composer in view`, async ({ page }) => {
      await page.setViewportSize({ width, height });
      await signInToDesk(page, TWO);
      await ask(page, "q1", LONG);
      await worker(page, "u1");
      const chat = await page.evaluate((shown) => {
        const mock = (globalThis as unknown as { __micoldMock: { setSessionInput(s: string, i: unknown): void } }).__micoldMock;
        const queue = Array.from({ length: 20 }, (_, i) => ({ id: i + 1, text: `waiting ${i + 1}`, pictures: [] }));
        for (const l of [1, 2]) mock.setSessionInput(`d1-p1-l${l}-s1`, { turn: shown === "stopped" ? { phase: "not_running" } : { phase: "busy", turn: 7, stop: shown === "overdue" ? "overdue" : "none" }, hold: true, queue });
      }, shown).then(() => page.getByTestId("coordinator-chat"));
      const queue = chat.getByRole("button", { name: "20 messages wait" });
      // The overdue notice stands in the place of the folded card.
      await expect(queue).toHaveCount(shown === "overdue" ? 0 : 1);
      if (shown === "open") {
        await queue.click();
        await expect(queue).toBeInViewport({ ratio: 0.99 });
        if (height > 667) expect((await chat.getByTestId("queue-list").boundingBox())!.height).toBeGreaterThanOrEqual(48);
      } else await expect(chat.getByTestId("queue-list")).toHaveCount(0);
      // A coordinator's session is not stopped on its own, and a folded queue says why it waits.
      await expect(chat.getByRole("button", { name: "Stop the session" })).toHaveCount(0);
      await expect(shown === "stopped" ? chat.getByText(/The agent is not running, so these cannot be sent yet/) : chat.getByRole("button", { name: /^Stop/ }).last()).toBeInViewport({ ratio: 0.99 });
      await expect(prompt(page)).toBeInViewport({ ratio: 0.99 });
      await expect(chat.getByTestId("composer-send")).toBeInViewport({ ratio: 0.99 });
      expect((await chat.getByTestId("transcript-scroll").boundingBox())!.height).toBeGreaterThanOrEqual(39);
      expect((await page.getByTestId("desk-item-area").boundingBox())!.height).toBeGreaterThanOrEqual(64);
      expect(await fits(page)).toBe(true);
    });

// #3218 (contracts/ui.md *Layout*): in the folded card of a low view Send all now comes with the list, which scrolls.
for (const height of [667, 844])
  test(`messages sent now under a long question at 390x${height} scroll in the card and leave the composer in view`, async ({ page }) => {
    await page.setViewportSize({ width: 390, height });
    await signInToDesk(page, TWO);
    await ask(page, "q1", LONG);
    await page.evaluate(() => {
      const mock = (globalThis as unknown as { __micoldMock: { setSessionInput(s: string, i: unknown): void } }).__micoldMock;
      const some = (from: number) => Array.from({ length: 5 }, (_, i) => ({ id: from + i, text: `message ${from + i}`, pictures: [] }));
      mock.setSessionInput("d1-p1-l1-s1", { turn: { phase: "busy", turn: 7, stop: "none" }, hold: false, queue: some(6), handed: some(1).map((m) => ({ ...m, when: "next_pause" })) });
    });
    const chat = page.getByTestId("coordinator-chat");
    const all = chat.getByRole("button", { name: "Send all now" });
    await expect(all).toHaveCount(0);
    await chat.getByRole("button", { name: "5 messages wait" }).click();
    await expect(all).toBeVisible();
    await chat.getByTestId("queue-row").last().scrollIntoViewIfNeeded();
    expect(await chat.getByTestId("queue-list").evaluate((n) => n.scrollTop)).toBeGreaterThan(0);
    await expect(prompt(page)).toBeInViewport({ ratio: 0.99 });
    await expect(chat.getByTestId("composer-send")).toBeInViewport({ ratio: 0.99 });
    expect(await fits(page)).toBe(true);
    await all.click();
    await expect(chat.getByTestId("queue-row")).toHaveCount(0);
    await expect(chat.getByRole("button", { name: "10 messages on their way" })).toBeVisible();
  });

// 3069 US5, FR-202, FR-203: the right column hides, the choice survives a reload, and the board starts without it.
test("the side column hides and shows from the bar, is kept after a reload, and starts hidden on the board and the Workers view", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signInToDesk(page, TWO);
  const side = page.getByTestId("desk-side");
  const centre = async () => (await page.getByTestId("desk-centre").boundingBox())!.width;
  await expect(side).toBeVisible();
  const narrow = await centre();
  await page.getByTestId("desk-side-toggle").click();
  await expect(side).toHaveCount(0);
  await expect.poll(centre).toBeGreaterThanOrEqual(narrow + 340);
  await page.reload();
  await github(page);
  await expect(page.getByTestId("desk")).toBeVisible();
  await expect(side).toHaveCount(0);
  await ask(page, "q1");
  await page.getByTestId("desk-needs-badge").click();
  await expect(page.getByTestId("question-q1")).toBeInViewport({ ratio: 1 });
  await page.getByTestId("desk-view-back").click();
  await page.getByTestId("desk-menu").click();
  await page.getByTestId("desk-open-queue").click();
  await expect(page.getByTestId("desk-queue-empty")).toBeVisible();
  await page.getByTestId("desk-view-back").click();
  await page.getByTestId("desk-side-toggle").click();
  await expect(side).toBeVisible();
  await page.getByTestId("coordinator-tab-kanban").click();
  await expect(page.getByTestId("coordinator-board")).toBeVisible();
  await expect(side).toHaveCount(0);
  await page.getByTestId("desk-side-toggle").click();
  await expect(side).toBeVisible();
  await page.reload();
  await github(page);
  await expect(page.getByTestId("coordinator-board")).toBeVisible();
  await expect(side).toBeVisible();
  // The Workers view is as wide as the board and shares its choice.
  await page.getByTestId("coordinator-tab-children").click();
  await expect(side).toBeVisible();
  await page.getByTestId("desk-side-toggle").click();
  await expect(side).toHaveCount(0);
  await page.getByTestId("coordinator-tab-kanban").click();
  await expect(side).toHaveCount(0);
});
