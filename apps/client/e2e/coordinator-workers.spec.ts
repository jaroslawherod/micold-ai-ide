// #2915 US6 (T043): a worker with a pod of its own, in a real browser: where it stands on the board, a
// kept pod with its unsaved work, a discard and a removal that ask again when the work changed, all by
// keyboard with the focus given back, on a phone, for a viewer, and a worker's daemon in Settings.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { boardTask, BOARD_PROJECT, createCoordinator, menuHasFocus, openDeskPart, provisionMock, pushChange, signInToDesk } from "./helpers";

const work = (path: string, files_total = 1) => ({
  read: "read",
  repositories: [{ label: "app", files: [{ path, state: "changed" }], files_total, commits: [{ short_hash: "abc1234", subject: "wip" }], commits_total: 1, stashes: [], stashes_total: 0 }],
});

const kept = (unit: string, unsaved: Record<string, unknown>) => ({
  kind: "upsert",
  entity: {
    type: "child",
    value: { unit, coordinator: "coord-1", project: BOARD_PROJECT, workspace: ["app"], state: "done", last_activity: 1_700_000_000, prs: [], ready_to_close: false, pod: { state: "kept", unsaved, can_discard: true } },
  },
});

async function open(page: Page, tab: "kanban" | "children" | "chat"): Promise<void> {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signInToDesk(page);
  await createCoordinator(page, "pods-c");
  await page.getByTestId(`coordinator-tab-${tab}`).click();
}

const violations = async (page: Page, within: string) =>
  (await new AxeBuilder({ page }).include(`[data-testid="${within}"]`).analyze()).violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`);

test("the board says that a worker starts, which attempt it is, and why a start made none", async ({ page }) => {
  await open(page, "kanban");
  await pushChange(page, boardTask("a", "plan", 0, { pod: { state: "starting" } }));
  await expect(page.getByTestId("task-pod-a")).toContainText("Its worker is starting");
  // The region that announces the change is there before the change.
  await expect(page.locator('[aria-live="polite"]').filter({ has: page.getByTestId("task-pod-a") })).toHaveCount(1);
  await pushChange(page, boardTask("a", "plan", 0, { pod: { state: "starting", attempt: 2, cause: "worker.pod.no_node" } }));
  await expect(page.getByTestId("task-pod-a")).toContainText("Its worker is starting, attempt 2: no node of the cluster has room for its pod");
  await pushChange(page, boardTask("a", "plan", 0, { pod: { state: "running" } }));
  await expect(page.getByTestId("task-pod-a")).toHaveCount(0);
  await pushChange(page, boardTask("b", "todo", 0, { start_cause: { no_room: true, cause: "worker.pod.quota" } }));
  await expect(page.getByTestId("task-pod-b")).toContainText("Not started, there was no room: the quota of the cluster is used up");
  expect(await violations(page, "task-b")).toEqual([]);
});

test("a kept pod is discarded by keyboard alone, asked again when its work changed", async ({ page }) => {
  await open(page, "children");
  await pushChange(page, kept("u1", work("src/a.rs", 3)));
  await expect(page.getByTestId("child-pod-u1")).toContainText("Closed with unsaved work");
  const list = page.getByTestId("kept-unsaved-u1");
  await expect(list).toContainText("app: 3 files, 1 commit");
  await expect(list).toContainText("Changed file src/a.rs");
  await expect(list).toContainText("and 2 more");
  expect(await violations(page, "kept-u1")).toEqual([]);

  const discard = page.getByTestId("kept-discard-u1");
  const dialog = page.getByTestId("discard-worker-dialog");
  await discard.focus();
  await page.keyboard.press("Enter");
  await expect(dialog).toContainText("Changed file src/a.rs");
  expect(await violations(page, "discard-worker-dialog")).toEqual([]);
  // Escape leaves the pod and gives the focus back.
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(discard).toBeFocused();

  await page.keyboard.press("Enter");
  await expect(dialog).toBeVisible();
  await pushChange(page, kept("u1", work("src/b.rs")));
  await page.getByTestId("discard-worker-dialog-confirm").focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("discard-worker-dialog-notice")).toBeVisible();
  await expect(dialog).toContainText("Changed file src/b.rs");
  await page.getByTestId("discard-worker-dialog-confirm").focus();
  await page.keyboard.press("Enter");
  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId("kept-u1")).toHaveCount(0);
});

// #2968 FR-012: the row of a worker whose pod was given back, wide, on a phone and right to left.
test("a worker without a pod says so, fits every width, and its session is asked for by keyboard", async ({ page }) => {
  const without = (unit: string, over: Record<string, unknown> = {}) => {
    const change = kept(unit, work(`src/${"a-long-folder-name/".repeat(6)}a.rs`));
    const now = Math.floor(Date.now() / 1000);
    const pod = { ...change.entity.value.pod, without_pod: { since: now - 3 * 3600, last_active: now - 4 * 3600, checked_at: now - 3 * 3600 }, ...over };
    return { ...change, entity: { ...change.entity, value: { ...change.entity.value, pod } } };
  };
  await open(page, "children");
  await pushChange(page, without("u1", { cause: "worker.pod.not_online" }));
  const mark = page.getByTestId("child-pod-u1");
  await expect(mark).toContainText("Closed: its files are kept and take no place. It did not come back:");
  await expect(page.getByTestId("without-pod-u1")).toContainText("3 hours ago");
  await expect(page.getByTestId("child-time-u1")).toHaveText("4 hours ago");
  expect(await violations(page, "kept-u1")).toEqual([]);

  const row = page.getByTestId("child-line-u1");
  const fits = async (where: string) => {
    const outside = await row.evaluate((el) => {
      const own = el.getBoundingClientRect();
      const inner = Array.from(el.querySelectorAll("*")).map((e) => e.getBoundingClientRect()).filter((r) => r.width > 0);
      return inner.filter((r) => r.left < own.left - 1 || r.right > own.right + 1).length;
    });
    expect(outside, where).toBe(0);
    const boxes = await Promise.all(["kept-discard-u1", "kept-start-u1"].map((id) => page.getByTestId(id).boundingBox()));
    const [discard, start] = boxes.map((b) => b!);
    expect(discard!.x + discard!.width <= start!.x + 1 || start!.x + start!.width <= discard!.x + 1 || discard!.y + discard!.height <= start!.y + 1, `${where}: the buttons do not overlap`).toBe(true);
  };
  await fits("wide");
  await page.evaluate(() => document.documentElement.setAttribute("dir", "rtl"));
  await fits("right to left");
  await page.setViewportSize({ width: 390, height: 844 });
  await openDeskPart(page, "children");
  await fits("right to left, 390 px");
  await page.evaluate(() => document.documentElement.setAttribute("dir", "ltr"));
  await fits("390 px");

  await page.getByTestId("kept-start-u1").focus();
  await page.keyboard.press("Enter");
  await expect(mark).toContainText("Its pod comes back, then its session starts");
  await expect(page.locator('[aria-live="polite"]').filter({ has: mark })).toHaveCount(1);
  await expect(page.getByTestId("kept-start-u1")).toHaveCount(0);
  await expect(page.getByTestId("kept-discard-u1")).toBeVisible();
});

// #2968 US2: the row of a worker whose open task has no work for it, or is on hold, beside one that works.
test("a worker that rests without a pod stands first, fits every width, and its session is started by keyboard", async ({ page }) => {
  const now = Math.floor(Date.now() / 1000);
  const rests = (unit: string) => {
    const change = kept(unit, {});
    const pod = { state: "running", can_discard: false, unsaved: work(`src/${"a-long-folder-name/".repeat(6)}a.rs`), without_pod: { since: now - 3 * 3600, last_active: now - 4 * 3600, checked_at: now - 3 * 3600 } };
    return { ...change, entity: { ...change.entity, value: { ...change.entity.value, state: "working", pod } } };
  };
  await open(page, "children");
  await pushChange(page, boardTask("a", "ci", 0, { unit: "u1", waiting: { cause: "checks" } }));
  await pushChange(page, boardTask("b", "implement", 0, { unit: "u2", holds_slot: false, hold: { since: now, by: { kind: "user", name: "ann" } } }));
  await pushChange(page, rests("u1"));
  await pushChange(page, rests("u2"));
  const mark = page.getByTestId("child-pod-u1");
  await expect(mark).toContainText("Its files are kept and take no place");
  await expect(mark).not.toContainText("Closed");
  await expect(page.getByTestId("kept-discard-u1")).toHaveCount(0);
  // A held one is resumed, not started.
  await expect(page.getByTestId("child-pod-u2")).toContainText("Its files are kept and take no place");
  await expect(page.getByTestId("kept-start-u2")).toHaveCount(0);
  expect(await violations(page, "kept-u1")).toEqual([]);
  const outside = () =>
    page.getByTestId("child-line-u1").evaluate((el) => {
      const own = el.getBoundingClientRect();
      const inner = Array.from(el.querySelectorAll("*")).map((e) => e.getBoundingClientRect()).filter((r) => r.width > 0);
      return inner.filter((r) => r.left < own.left - 1 || r.right > own.right + 1).length;
    });
  expect(await outside(), "wide").toBe(0);
  await page.setViewportSize({ width: 390, height: 844 });
  await openDeskPart(page, "children");
  expect(await outside(), "390 px").toBe(0);
  await page.getByTestId("kept-start-u1").focus();
  await page.keyboard.press("Enter");
  await expect(mark).toContainText("Its pod comes back, then its session starts");
  await expect(page.getByTestId("kept-start-u1")).toHaveCount(0);
});

test("a worker that cannot be reached says so, is announced, and is discarded by keyboard or comes back", async ({ page }) => {
  const away = { state: "unreachable", cause: "worker.pod.unreachable", can_discard: true };
  const child = (pod: Record<string, unknown>) => {
    const change = kept("u1", {});
    return { ...change, entity: { ...change.entity, value: { ...change.entity.value, state: "working", pod } } };
  };
  await open(page, "kanban");
  await pushChange(page, boardTask("a", "plan", 0, { pod: { state: "running" } }));
  await pushChange(page, boardTask("a", "plan", 0, { pod: away, blocks: [{ cause: "unreachable" }] }));
  await expect(page.getByTestId("task-pod-a")).toContainText("Its worker cannot be reached: its pod does not answer, its work is kept there");
  await expect(page.locator('[aria-live="polite"]').filter({ has: page.getByTestId("task-pod-a") })).toHaveCount(1);
  await expect(page.getByTestId("task-a")).toContainText("its worker cannot be reached for now");
  expect(await violations(page, "task-a")).toEqual([]);
  await pushChange(page, boardTask("a", "plan", 0, { pod: { state: "running" } }));
  await expect(page.getByTestId("task-pod-a")).toHaveCount(0);

  await page.getByTestId("coordinator-tab-children").click();
  await pushChange(page, child(away));
  await expect(page.getByTestId("child-pod-u1")).toContainText("Its worker cannot be reached");
  await expect(page.getByTestId("kept-start-u1")).toHaveCount(0);
  const discard = page.getByTestId("kept-discard-u1");
  const dialog = page.getByTestId("discard-worker-dialog");
  await discard.focus();
  await page.keyboard.press("Enter");
  await expect(dialog).toContainText("What is unsaved could not be read: its daemon is offline.");
  expect(await violations(page, "discard-worker-dialog")).toEqual([]);
  // Back before the answer: there is nothing to discard any more.
  await pushChange(page, child({ state: "running" }));
  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId("child-pod-u1")).toHaveCount(0);

  await pushChange(page, child(away));
  await discard.focus();
  await page.keyboard.press("Enter");
  await page.getByTestId("discard-worker-dialog-confirm").focus();
  await page.keyboard.press("Enter");
  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId("child-pod-u1")).toHaveCount(0);
});

test("a removal lists the work it takes, and asks before it takes it", async ({ page }) => {
  await open(page, "chat");
  await pushChange(page, kept("u1", work("src/a.rs")));
  await page.getByTestId("desk-menu").focus();
  await page.keyboard.press("Enter");
  const remove = page.getByRole("menuitem", { name: "Remove" });
  await menuHasFocus(remove);
  await remove.focus();
  await page.keyboard.press("Enter");
  const dialog = page.getByTestId("coordinator-remove-dialog");
  await page.getByTestId("coordinator-remove-dialog-confirm").click();
  await expect(page.getByTestId("remove-loss-u1")).toContainText("Changed file src/a.rs");
  expect(await violations(page, "coordinator-remove-dialog")).toEqual([]);
  await page.getByTestId("coordinator-remove-dialog-confirm").click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId("desk-empty")).toBeVisible();
  await expect(page.getByTestId("coordinator-row-pods-c")).toHaveCount(0);
});

test("a viewer sees the kept work and no way to discard it", async ({ page }) => {
  await open(page, "children");
  await pushChange(page, kept("u1", work("src/a.rs")));
  await expect(page.getByTestId("kept-discard-u1")).toBeVisible();
  await provisionMock(page, "setRole", "viewer");
  await expect(page.getByTestId("kept-discard-u1")).toHaveCount(0);
  await expect(page.getByTestId("kept-start-u1")).toHaveCount(0);
  await expect(page.getByTestId("kept-unsaved-u1")).toContainText("Changed file src/a.rs");
});

test("on a phone nothing of a kept pod or its dialog sticks out", async ({ page }) => {
  await open(page, "children");
  await page.setViewportSize({ width: 390, height: 844 });
  await openDeskPart(page, "children");
  await pushChange(page, kept("u1", work(`src/${"a_long_name_".repeat(12)}.rs`, 40)));
  await expect(page.getByTestId("kept-unsaved-u1")).toBeVisible();
  const fits = () => page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);
  expect(await fits()).toBe(true);
  for (const id of ["kept-unsaved-u1", "kept-discard-u1", "kept-start-u1"]) {
    const box = (await page.getByTestId(id).boundingBox())!;
    expect(box.x + box.width).toBeLessThanOrEqual(390);
  }
  await page.getByTestId("kept-discard-u1").click();
  await expect(page.getByTestId("discard-worker-dialog-confirm")).toBeInViewport();
  expect(await fits()).toBe(true);
});

test("the workers are a table across the pane, each named by its task; a phone stacks them (3069 FR-209)", async ({ page }) => {
  await open(page, "children");
  await page.setViewportSize({ width: 1920, height: 1000 });
  const worker = (unit: string) => ({ kind: "upsert", entity: { type: "child", value: { unit, coordinator: "coord-1", project: BOARD_PROJECT, workspace: ["app"], state: "working", last_activity: 1_700_000_000, prs: [{ repository: "app", number: 7 }], ready_to_close: false } } });
  await pushChange(page, boardTask("t1", "implement", 0, { unit: "u1", title: "Fix the parser" }));
  await pushChange(page, worker("u1"));
  await pushChange(page, worker("u2"));
  const table = page.getByRole("table", { name: "Workers" });
  await expect(table.getByRole("columnheader")).toHaveText(["Task", "State", "Project", "Model and effort", "Last activity", "Pull requests"]);
  await expect(table.getByRole("row")).toHaveCount(3);
  await expect(page.getByTestId("child-name-u1")).toHaveText("Fix the parser");
  await expect(page.getByTestId("child-name-u2")).not.toHaveText("Fix the parser");
  const pane = (await page.getByTestId("coordinator-children").boundingBox())!;
  const box = (await table.boundingBox())!;
  expect(Math.abs(box.width - pane.width)).toBeLessThanOrEqual(1);
  // The view starts without the right column, as the board does: the table has the whole pane.
  const column = (await page.getByTestId("content-pane").boundingBox())!;
  await expect(page.getByTestId("desk-side")).toHaveCount(0);
  expect(column.width - box.width).toBeLessThanOrEqual(40);
  expect(await violations(page, "coordinator-children")).toEqual([]);
  // A pull request's chip says all of it in the table's cell (CI's fonts are wider).
  const chip = page.getByTestId("child-pr-u1");
  const whole = async () => {
    await expect(chip).toContainText("#7");
    expect(await chip.evaluate((el) => [el, ...Array.from(el.querySelectorAll("*"))].every((n) => n.scrollWidth <= n.clientWidth + 1))).toBe(true);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true);
  };
  await whole();
  // Just over the width the table needs, where its columns are narrowest.
  await page.setViewportSize({ width: Math.round(1920 - (box.width - 804)), height: 900 });
  await expect(page.getByRole("columnheader")).toHaveCount(6);
  const narrowest = (await table.boundingBox())!.width;
  expect(narrowest).toBeGreaterThanOrEqual(800);
  expect(narrowest).toBeLessThanOrEqual(812);
  await whole();
  // At 1280 the pane holds the six columns.
  await page.setViewportSize({ width: 1280, height: 900 });
  await expect(page.getByRole("columnheader")).toHaveCount(6);
  await whole();
  // With the column shown there is no room for them: the rows stack beside it.
  await page.getByTestId("desk-side-toggle").click();
  await expect(page.getByTestId("desk-side")).toBeVisible();
  await expect(page.getByRole("list", { name: "Workers" })).toBeVisible();
  await expect(page.getByRole("columnheader")).toHaveCount(0);
  await whole();
  await page.setViewportSize({ width: 390, height: 844 });
  await openDeskPart(page, "children");
  await expect(page.getByTestId("child-name-u1")).toHaveText("Fix the parser");
  await expect(page.getByRole("columnheader")).toHaveCount(0);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true);
  // The whole width of the row opens the worker, as high as a finger needs.
  const opener = (await page.getByTestId("child-row-u1").boundingBox())!;
  const line = (await page.getByTestId("child-line-u1").boundingBox())!;
  expect(opener.height).toBeGreaterThanOrEqual(40);
  expect(Math.abs(opener.width - line.width)).toBeLessThanOrEqual(1);
  await page.getByTestId("child-row-u1").click();
  await expect(page.getByTestId("child-transcript")).toBeVisible();
});

// #3079: a worker that waits for room is offered its last size.
const size = (memory: string) => ({ memory, memory_request: memory, cpu: "2", cpu_request: "2" });
const lastSizeWorker = (pod: Record<string, unknown>) => {
  const change = kept("u1", {});
  return { ...change, entity: { ...change.entity, value: { ...change.entity.value, state: "working", pod } } };
};
const waits = lastSizeWorker({
  state: "unreachable",
  cause: "worker.pod.waiting_for_room",
  can_discard: true,
  last_size: { stage: "waits", size: size("2Gi"), waits_for: size("4Gi"), out_of_memory: true, can_choose: true },
});

test("a worker that waits for room goes on at its last size by keyboard", async ({ page }) => {
  await open(page, "children");
  await pushChange(page, waits);
  await expect(page.getByTestId("child-pod-u1")).toContainText("Its worker waits for room for a pod of 4 GiB, 2 CPUs; its last one had 2 GiB, 2 CPUs");
  await expect(page.getByTestId("kept-out-of-memory-u1")).toContainText("It ran out of memory at 2 GiB, 2 CPUs.");
  expect(await violations(page, "kept-u1")).toEqual([]);
  const go = page.getByRole("button", { name: /^Go on with 2\sGiB, 2 CPUs/ });
  await go.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("child-pod-u1")).toContainText("Starts with its last size");
  await expect(page.getByTestId("kept-go-on-u1")).toHaveCount(0);
  await expect(page.locator('[aria-live="polite"]').filter({ has: page.getByTestId("child-pod-u1") })).toHaveCount(1);
});

test("on a phone the list of workers is two actions from going on at the last size (SC-001)", async ({ page }) => {
  await open(page, "kanban");
  await page.setViewportSize({ width: 390, height: 844 });
  await pushChange(page, waits);
  await openDeskPart(page, "children");
  const go = page.getByTestId("kept-go-on-u1");
  await expect(go).toBeVisible();
  const box = (await go.boundingBox())!;
  expect(box.x + box.width).toBeLessThanOrEqual(390);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true);
  await go.click();
  await expect(page.getByTestId("child-pod-u1")).toContainText("Starts with its last size");
});

// The mock lives in the page, so the second window gets from its feed what the orchestrator pushes to every window.
test("a second window shows the choice without a reload", async ({ page, context }) => {
  const other = await context.newPage();
  for (const window of [page, other]) {
    await open(window, "children");
    await pushChange(window, waits);
    await expect(window.getByTestId("kept-go-on-u1")).toBeVisible();
  }
  await page.getByTestId("kept-go-on-u1").click();
  await pushChange(other, lastSizeWorker({ state: "running", last_size: { stage: "starting", size: size("2Gi") } }));
  await expect(other.getByTestId("child-pod-u1")).toContainText("Starts with its last size");
  await expect(other.getByTestId("kept-go-on-u1")).toHaveCount(0);
});

// #3079 US3: a proposal for a larger size says whether the cluster has room for it, and is answered as before.
const larger = (id: string) => ({
  kind: "upsert",
  entity: {
    type: "question",
    value: {
      request_id: id, coordinator: "coord-1", asker_session: "s1", subject: "server subject", body: "", options: ["Confirm", "Decline"], created_at: 1, escalated: true, user_only: true, status: "pending",
      proposal: { id, project: BOARD_PROJECT, setting: "memory", old_value: "4Gi", new_value: "8Gi", reason: "The build was killed while linking.", evidence: [], user_asked: true, affects: { workers: 2, restarts: 1 }, coordinator: "coord-1", created_at: 1, state: "open" },
    },
  },
});

for (const [answer, said, width] of [
  ["no_room", "No room in the cluster for it now. This holds for now. You can still confirm. A worker that starts again for it would wait for room, and can go on at its last size.", 390],
  ["unknown", "Not known for now whether the cluster has room for it.", 1280],
] as const) {
  test(`a proposal says ${answer === "no_room" ? "that there is no room" : "that room is not known"}, and can still be confirmed (#3079)`, async ({ page }) => {
    await open(page, "chat");
    await page.setViewportSize({ width, height: 900 });
    // The page draws once at the new width before the app hears of it: wait for the phone layout, which has no tabs (#3407).
    await expect(page.getByTestId("coordinator-tab-chat")).toHaveCount(width < 600 ? 0 : 1);
    await page.evaluate((a) => (globalThis as unknown as { __micoldMock: { setProposalRoom(id: string, answer: string): void } }).__micoldMock.setProposalRoom("p1", a), answer);
    await pushChange(page, larger("p1"));
    await expect(page.getByTestId("proposal-room-p1")).toContainText(said);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true);
    expect(await violations(page, "proposal-room-p1")).toEqual([]);
    await expect(page.getByTestId("proposal-decline-p1")).toBeEnabled();
    await page.getByTestId("proposal-confirm-p1").click();
    await expect(page.getByTestId("question-p1")).toHaveCount(0);
  });
}
