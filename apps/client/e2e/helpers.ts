// Shared steps of the Playwright specs (#1735, M4): sign in through the mock and drive its feed.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, type Locator, type Page } from "@playwright/test";

/** Signs in with the mock's first provider and stays on the coordinator desk (#2989). */
export async function signInToDesk(page: Page, address = "/"): Promise<void> {
  await page.goto(address);
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("desk")).toBeVisible();
}

/** Opens "All sessions" from the desk, on any width; lands on the Overview. */
export async function openAllSessions(page: Page): Promise<void> {
  const wide = (page.viewportSize()?.width ?? 1280) >= 600;
  if (!wide) await page.getByTestId("nav-toggle").click();
  await page.getByTestId("all-sessions-entry").or(page.getByTestId("rail-destination-all-sessions")).click();
  await expect(page.getByTestId("overview-pane")).toBeVisible();
}

/** Opens the app, signs in and opens "All sessions", the former main screen (#2989). */
export async function signIn(page: Page): Promise<void> {
  await signInToDesk(page);
  await openAllSessions(page);
}

/** Pushes one change through the mock feed (`globalThis.__micoldMock`, mock builds only). */
export async function pushChange(page: Page, change: Record<string, unknown>): Promise<void> {
  await page.evaluate((c) => (globalThis as unknown as { __micoldMock: { pushChange(c: unknown): void } }).__micoldMock.pushChange(c), change);
}

/** Waits until the open menu that holds `item` has the keyboard: it takes the focus once it has faded in, so a focus set before that is lost. */
export async function menuHasFocus(item: Locator): Promise<void> {
  await expect.poll(() => item.evaluate((n) => n.parentElement!.contains(document.activeElement))).toBe(true);
}

/** The control `name` ("Edit message: text") of a waiting message: a button of its row or, where the queue card is narrow, an item of the row's menu, which this opens by keyboard (#3218). */
export async function queueControl(page: Page, name: string): Promise<Locator> {
  const button = page.getByRole("button", { name, exact: true });
  const more = page.getByRole("button", { name: `More actions: ${name.slice(name.indexOf(": ") + 2)}`, exact: true });
  await expect(button.or(more)).toBeVisible();
  if (await button.isVisible()) return button;
  await more.focus();
  await page.keyboard.press("Enter");
  // A disabled item's name goes on with why.
  const item = page.getByRole("menuitem", { name });
  await menuHasFocus(item);
  return item;
}

/** Makes every load of this page start in `locale`, as a choice saved in Settings would (2174 FR-014). */
export async function startInLocale(page: Page, locale: string): Promise<void> {
  await page.addInitScript((code) => window.localStorage.setItem("micold.locale", code), locale);
}

/** Opens Settings from the top bar: its button, or an entry of the bar's menu where the bar lacks room (3069 FR-011). */
export async function openSettingsPage(page: Page): Promise<void> {
  const entry = page.getByTestId("settings-open");
  const menu = page.getByTestId("desk-menu").or(page.getByTestId("session-menu")).or(page.getByTestId("bar-menu"));
  await expect(entry.or(menu).first()).toBeVisible();
  if (!(await entry.isVisible())) await menu.click();
  await entry.click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
}

/** Opens Settings › `section` from the top app bar, on any width (2174 FR-013). */
export async function openSettings(page: Page, section: string): Promise<void> {
  await openSettingsPage(page);
  await page.getByTestId(`settings-section-${section}`).click();
  await expect(page.getByTestId(`settings-body-${section}`)).toBeVisible();
}

/** Picks the language named `name` in Settings › Appearance, then goes back to the home screen. */
export async function pickLocale(page: Page, name: string): Promise<void> {
  await openSettings(page, "appearance");
  await page.getByRole("radio", { name }).click();
  while (new URL(page.url()).pathname.startsWith("/settings")) await page.goBack();
  await expect(page.getByTestId("overview-pane")).toBeVisible();
}

type Mock = { storePromptTemplate(daemon: string, text: string): void };

/** Stores daemon `d1`'s default prompt template in the mock (mock builds only). */
export async function storePromptTemplate(page: Page, text: string): Promise<void> {
  await page.evaluate((t) => (globalThis as unknown as { __micoldMock: Mock }).__micoldMock.storePromptTemplate("d1", t), text);
}

/** Opens the first (structured) session after the mock gave it a seeded history (2296 M1). */
export async function openSeeded(page: Page, seed: "seedToolRun" | "seedToolEdgeCases" | "seedLongTranscript"): Promise<void> {
  await signIn(page);
  await page.evaluate((name) => (globalThis as unknown as { __micoldMock: Record<string, (session: string) => void> }).__micoldMock[name]!("d1-p1-l1-s1"), seed);
  await page.getByTestId("session-row").first().click();
}

/** Starts a session from the open New session dialog (opened from the drawer or the rail): Next on the Picker, then Start on Details (2310). */
export async function startNewSession(page: Page): Promise<void> {
  const dialog = page.getByTestId("new-session-dialog");
  await dialog.getByTestId("new-session-next").click();
  await dialog.getByTestId("new-session-start").click();
}

/** Picks an item of the message box's indicator menu (#3521); `model`, `mode` and `effort` then show their choices, of which `choice` is one. */
export async function pickFromComposerMenu(page: Page, item: "model" | "mode" | "effort" | "expand", choice?: string): Promise<void> {
  await page.getByTestId("composer-menu").click();
  await page.getByTestId(`composer-menu-${item}`).click();
  if (choice !== undefined) await page.getByTestId(`composer-menu-${item}-${choice}`).click();
}

type ProvisionMock = { setRole(role: string): void };

/** Calls one of the mock's role hooks (#1957; mock builds only). */
export async function provisionMock<K extends keyof ProvisionMock>(page: Page, hook: K, ...args: Parameters<ProvisionMock[K]>): Promise<void> {
  await page.evaluate(([h, a]) => ((globalThis as unknown as { __micoldMock: Record<string, (...x: unknown[]) => void> }).__micoldMock[h as string]!)(...(a as unknown[])), [hook, args] as const);
}

/** Shows a part of the selected coordinator, on any width: a tab, or on a phone its view from the overflow menu (#2989). */
export async function openDeskPart(page: Page, part: "kanban" | "children"): Promise<void> {
  if ((page.viewportSize()?.width ?? 1280) >= 600) return page.getByTestId(`coordinator-tab-${part}`).click();
  await page.getByTestId("desk-menu").click();
  await page.getByTestId(part === "kanban" ? "desk-open-board" : "desk-open-workers").click();
}

/** Creates coordinator `name` over the mock's seeded project from the desk's list and lands on it (#2778, #2989). */
export async function createCoordinator(page: Page, name: string): Promise<void> {
  if ((page.viewportSize()?.width ?? 1280) < 600) await page.getByTestId("nav-toggle").click();
  await page.getByTestId("new-coordinator-action").click();
  const dialog = page.getByTestId("new-coordinator-dialog");
  await dialog.getByTestId("new-coordinator-name").locator("input").or(dialog.getByRole("textbox").first()).first().fill(name);
  await dialog.getByRole("checkbox").first().click();
  await dialog.getByTestId("new-coordinator-submit").click();
  await expect(page.getByTestId("coordinator-name")).toContainText(name);
  // The dialog's fade-out over the page would read as low contrast to axe.
  await expect(dialog).toHaveCount(0);
}

/**
 * Gives the mock's first coordinator (`coord-1`, the first one a fresh page creates) two children
 * and a question waiting for the user (#2778 T053), so the children and Needs-you panes show rows.
 */
export async function seedChildren(page: Page): Promise<void> {
  await openDeskPart(page, "children");
  const child = (unit: string, state: string, extra: Record<string, unknown> = {}) => ({
    kind: "upsert",
    entity: {
      type: "child",
      value: {
        unit,
        coordinator: "coord-1",
        session: `${unit}-s`,
        project: "p1",
        workspace: ["app"],
        state,
        last_activity: 1_700_000_000,
        prs: [],
        ready_to_close: false,
        ...extra,
      },
    },
  });
  await pushChange(page, child("u1", "waiting_on_user", { question: "rq-1" }));
  await pushChange(page, child("u2", "ready_for_review", { prs: [{ repository: "app", number: 41 }] }));
  await pushChange(page, {
    kind: "upsert",
    entity: {
      type: "question",
      value: {
        request_id: "rq-1",
        coordinator: "coord-1",
        asker_session: "u1-s",
        asker_unit: "u1",
        subject: "Base?",
        body: "main or next",
        options: ["main", "next"],
        escalated: true,
        status: "pending",
        created_at: 1_700_000_000,
      },
    },
  });
  // On a wide desk the Workers view starts without the right column (3069 FR-202), which has the question.
  if ((page.viewportSize()?.width ?? 1280) >= 1100) {
    await page.getByTestId("desk-side-toggle").click();
    await expect(page.getByTestId("question-rq-1")).toBeVisible();
  }
  await expect(page.getByTestId("child-state-u1")).toBeVisible();
  // The column narrows the Workers table, which stacks under 800 px (`WORKERS_TABLE_MIN_WIDTH`) once it has
  // measured itself, and every cell is then a new element: a box read before that is `null` (#3377).
  await expect.poll(() => page.getByTestId("children-list").evaluate((el) => (el as HTMLElement).offsetWidth < 800 === (el.getAttribute("role") === "list"))).toBe(true);
}

/**
 * Waits until `part`, or the surface of a dialog named by it, has stopped changing colour: fully faded in,
 * and no CSS transition running, such as a button's 150 ms one from disabled to enabled. axe reads the
 * colours of the moment, which are too low in contrast on the way (#3377).
 */
export async function settled(part: Locator): Promise<void> {
  await expect
    .poll(() =>
      part.evaluate((el) => {
        const shown = el.querySelector(`[data-testid="${el.getAttribute("data-testid")}-surface"]`) ?? el;
        for (let n: Element | null = shown; n; n = n.parentElement) if (getComputedStyle(n).opacity !== "1") return false;
        return !shown.getAnimations({ subtree: true }).some((a) => a instanceof CSSTransition);
      }),
    )
    .toBe(true);
}

/** The registry identity of the mock's seeded project, which `createCoordinator` selects. */
export const BOARD_PROJECT = "remote:github.com/acme-org/app";

/** The test id of `phase`'s column on the board of the mock's project. */
export const boardColumn = (phase: string): string => `board-${BOARD_PROJECT}-${phase}`;

/** An item of the mock's first coordinator (`coord-1`) as the feed carries it (#2814). */
export const boardTask = (id: string, phase: string, position: number, extra: Record<string, unknown> = {}): Record<string, unknown> => ({
  kind: "upsert",
  entity: {
    type: "task",
    value: { id, coordinator: "coord-1", title: `task ${id}`, project: BOARD_PROJECT, phase, phase_since: 1_700_000_000, holds_slot: true, position, ...extra },
  },
});

/** An open, green pull request of `unit` at `head` on the board's project (#2814 US4). */
export const boardPr = (number: number, unit: string, head: string): Record<string, unknown> => ({
  kind: "upsert",
  entity: {
    type: "pr",
    value: { key: `${BOARD_PROJECT}/app#${number}`, coordinator: "coord-1", project: BOARD_PROJECT, repository: "app", number, state: "open", ci: "passing", review: "none", units: [unit], head: head.slice(0, 7), head_full: head },
  },
});

/** Opens the reject dialog of a new item in REVIEW/SHIP: the one with every field (#2814 US4). */
export async function openDecision(page: Page): Promise<void> {
  await openDeskPart(page, "kanban");
  await pushChange(page, boardPr(90, "u-dlg", "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678"));
  await pushChange(page, boardTask("dlg", "review_ship", 90, { unit: "u-dlg", waiting: { cause: "decision" } }));
  await (await taskAction(page, "dlg", "reject")).click();
  await expect(page.getByTestId("decision-dialog")).toBeVisible();
}

/**
 * Gives the mock's first coordinator (`coord-1`) the board of the contract's scenario (#2814 FR-062):
 * an item in every phase and ending, every mark and cause, IMPLEMENT over its limit and CI full. The same
 * rows are checked against the orchestrator (`ws_board_contract.rs`).
 */
export async function seedBoard(page: Page): Promise<void> {
  await openDeskPart(page, "kanban");
  const scenarios = JSON.parse(readFileSync(join(__dirname, "../../../packages/protocol/tests/vectors/board-scenarios.json"), "utf8")) as { name: string; steps: { push?: Record<string, unknown>[] }[] }[];
  const all = scenarios.find((s) => s.name.startsWith("the runtime pushes every phase"))!;
  // The hook takes the client's own change: its row types are written with a hyphen (`wire.ts`).
  const fill = (value: unknown): unknown => JSON.parse(JSON.stringify(value).replaceAll('"project_board"', '"project-board"').replaceAll('"$coordinator"', '"coord-1"').replaceAll('"$project"', JSON.stringify(BOARD_PROJECT)));
  for (const change of all.steps.flatMap((s) => s.push ?? [])) await pushChange(page, fill(change) as Record<string, unknown>);
  await expect(page.getByTestId("task-t3")).toBeVisible();
}

/** Adds a project to the first daemon through the sidebar's dialog. */
export async function addProject(page: Page, by: "url" | "path", value: string): Promise<void> {
  await page.getByTestId("add-project-action").first().click();
  const dialog = page.getByTestId("add-project-dialog");
  await dialog.getByRole("radio", { name: by === "url" ? "GitHub URL" : "Path on the daemon" }).click();
  await page.getByTestId(`add-project-${by}`).fill(value);
  await dialog.getByRole("button", { name: "Add" }).click();
  await expect(dialog).toHaveCount(0);
}

/** Runs `check` with the top bar's details panel open (3069 FR-006), and closes it again. */
export async function withDetails(page: Page, check: () => Promise<void>): Promise<void> {
  await page.getByTestId("bar-details").click();
  await expect(page.getByTestId("bar-details-panel")).toBeVisible();
  await check();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("bar-details-panel")).toHaveCount(0);
}

/** The selected coordinator's settings view, opened from the desk menu and left by its back control. */
export async function withCoordinatorSettings(page: Page, check: () => Promise<void>): Promise<void> {
  await page.getByTestId("desk-menu").click();
  await page.getByTestId("desk-open-settings").click();
  await expect(page.getByTestId("coordinator-settings")).toBeVisible();
  await check();
  await page.getByTestId("desk-view-back").click();
  await expect(page.getByTestId("coordinator-settings")).toHaveCount(0);
}

/** Opens a session from All sessions: the card of project-11's `worktree`, its line `session` (the first without it). */
export async function openFromOverview(page: Page, worktree: string, session?: string): Promise<void> {
  const card = page.getByTestId("overview-card").and(page.locator(`[aria-label^="project-11: ${worktree}"]`));
  const lines = card.getByTestId("overview-session");
  await (session ? lines.filter({ hasText: session }) : lines).first().click();
}

/** An action of the card of task `id`, in the card's one menu (3069 FR-205), which this opens. */
export async function taskAction(page: Page, id: string, name: string): Promise<Locator> {
  const item = page.getByTestId(`task-${name}-${id}`);
  if ((await item.count()) === 0) await page.getByTestId(`task-menu-${id}`).click();
  return item;
}

/** The same with the keyboard alone: the menu's button and then the item, each by Enter. */
export async function enterTaskAction(page: Page, id: string, name: string): Promise<void> {
  await page.getByTestId(`task-menu-${id}`).focus();
  await page.keyboard.press("Enter");
  await menuHasFocus(page.getByTestId(`task-${name}-${id}`));
  await page.getByTestId(`task-${name}-${id}`).focus();
  await page.keyboard.press("Enter");
}

/** Where the real orchestrator is, when a Rust test plays the installation and runs the spec with `playwright.real.config.ts`. */
export const REAL = process.env.MICOLD_REAL_ORCHESTRATOR;

/**
 * Takes the export of a `real orchestrator` case to the harness's orchestrator at `address`, which has no
 * sign-in page. The export is built for the local stack's port, and the harness allows one origin
 * (`playwright.real.config.ts`).
 */
export async function dialRealOrchestrator(page: Page, address: string): Promise<void> {
  // The page's refresh gets the token that the harness takes.
  await page.route("http://127.0.0.1:8730/auth/refresh", (route) =>
    route.fulfill({ json: { access_token: process.env.MICOLD_REAL_TOKEN, expires_in: 3600 }, headers: { "access-control-allow-origin": "http://127.0.0.1:8731", "access-control-allow-credentials": "true" } }),
  );
  await page.routeWebSocket("ws://127.0.0.1:8730/api/ws", (client) => {
    const server = new WebSocket(`ws://${address}/api/ws`, { headers: { origin: "http://127.0.0.1:8731" } } as unknown as string[]);
    const early: (string | Buffer)[] = [];
    client.onMessage((m) => (server.readyState === WebSocket.OPEN ? server.send(m as string) : void early.push(m)));
    server.onopen = () => early.splice(0).forEach((m) => server.send(m as string));
    server.onmessage = (e) => client.send(e.data as string);
    server.onclose = () => void client.close();
    client.onClose(() => server.close());
  });
}
