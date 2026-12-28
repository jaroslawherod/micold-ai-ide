// #3030: the bottom of the main screen, against the mock: one message box as wide as its pane with nothing
// below it, the status under the coordinator list, and what waits elsewhere. The rows E1 to E15 are those of
// specs/3030-desk-bottom/plan.md. The mock holds two daemons and thirteen waiting sessions.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Locator, type Page } from "@playwright/test";
import { menuHasFocus, openAllSessions, openDeskPart, pushChange, startInLocale } from "./helpers";

const TWO = "/?mock-coordinators=alpha,beta";
const WIDE = { width: 1440, height: 900 };
const PHONE = { width: 390, height: 844 };
const PROJECT = "remote:github.com/acme-org/app";
const LONG_QUESTION = { body: "a long line of the question that wraps on a small screen\n".repeat(40), options: Array.from({ length: 12 }, (_, n) => `option ${n}`) };

type Row = Record<string, unknown>;
type Hook = "setSessionInput" | "dropConnection" | "restoreConnection" | "refuseNextPrompt" | "setPlanUsage";
const push = (page: Page, type: string, value: Row) => pushChange(page, { kind: "upsert", entity: { type, value } });
const remove = (page: Page, type: string, id: string) => pushChange(page, { kind: "remove", entity: { type, id } });
const ask = (page: Page, request_id: string, over: Row = {}) =>
  push(page, "question", { request_id, coordinator: "coord-1", asker_session: "u1-s", asker_unit: "u1", subject: `Base ${request_id}?`, body: "main or next", options: ["main", "next"], escalated: true, status: "pending", created_at: 1_700_000_000, ...over });
const worker = (page: Page, unit: string, over: Row = {}) => push(page, "child", { unit, coordinator: "coord-1", session: "d1-p1-l2-s1", project: PROJECT, workspace: ["app"], state: "working", last_activity: 1_700_000_000, prs: [], ready_to_close: false, ...over });
const daemon = (page: Page, id: string, status: string, name = id === "d1" ? "workstation" : "build-box") => push(page, "daemon", { id, name, status });
const mock = (page: Page, hook: Hook, ...args: unknown[]) =>
  page.evaluate(([h, a]) => ((globalThis as unknown as { __micoldMock: Record<string, (...x: unknown[]) => void> }).__micoldMock[h as string]!)(...(a as unknown[])), [hook, args] as const);
const plan = (usedTenths: number) => ({ windows: [{ key: "five_hour", name: "5-hour", usedTenths, resetsAt: Math.floor(Date.now() / 1000) + 7200 }, { key: "seven_day", name: "weekly", usedTenths: 100 }], headline: 0, warnPercent: 80, obtainedAt: 1 });
/** The fixture's sessions that wait for the user: every fifth of the sixty, and one more of the Runs worktree. */
const WAITING = [...Array.from({ length: 12 }, (_, i) => i * 5 + 1).map((n) => `d${Math.floor(n / 30) + 1}-p${(Math.floor(n / 10) % 3) + 1}-l${(Math.floor(n / 2) % 5) + 1}-s${(n % 2) + 1}`), "d1-p1-l2-s5"];

/** Opens the desk on alpha, with what `before` sets in the mock before the first read. */
async function desk(page: Page, before: (page: Page) => Promise<void> = async () => undefined, address = TWO): Promise<void> {
  await page.goto(address);
  await expect(page.getByRole("button", { name: /GitHub/ })).toBeVisible();
  await before(page);
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("desk")).toBeVisible();
}

const field = (page: Page) => page.getByTestId("composer-input");
const box = async (l: Locator) => (await l.boundingBox())!;
const whole = (l: Locator) => expect(l).toBeInViewport({ ratio: 1 });
const fits = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);
const phone = (page: Page) => page.viewportSize()!.width < 600;
const openMenu = async (page: Page) => {
  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("modal-drawer")).toBeVisible();
};
const picture = { name: "a.png", mimeType: "image/png", buffer: Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==", "base64") };
/** Drops files on the message box, as the user would from a folder. */
const dropFile = (page: Page, name: string, base64: string, type: string) =>
  page.getByTestId("composer").evaluate(
    (node, [name, base64, type]) => {
      const data = new DataTransfer();
      data.items.add(new File([Uint8Array.from(atob(base64!), (c) => c.charCodeAt(0))], name!, { type: type! }));
      node.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: data }));
    },
    [name, base64, type],
  );

/** What a pane shows below the message box: the test ids or texts of anything with content under its lower edge, beside it excluded. */
const below = (page: Page) =>
  page.getByTestId("composer-box").evaluate((node) => {
    const edge = node.getBoundingClientRect();
    return Array.from(document.querySelectorAll<HTMLElement>("[data-testid], [role=button], input, textarea"))
      .filter((el) => !el.contains(node))
      .filter((el) => {
        const r = el.getBoundingClientRect();
        return r.height > 0 && r.width > 0 && r.top >= edge.bottom - 1 && r.top < window.innerHeight && r.left < edge.right && r.right > edge.left;
      })
      .map((el) => el.getAttribute("data-testid") ?? el.tagName);
  });

for (const size of [WIDE, PHONE])
  test.describe(`the message box at ${size.width}x${size.height}`, () => {
    test.use({ viewport: size });

    test("E1 nothing is below the message box, and no view of the desk has the strip", async ({ page }) => {
      await desk(page);
      await whole(page.getByTestId("composer-box"));
      expect(await below(page)).toEqual([]);
      const edge = await box(page.getByTestId("composer-box"));
      expect(edge.y + edge.height).toBeGreaterThan(size.height - 20);
      const strip = page.getByTestId("status-bar");
      await expect(strip).toHaveCount(0);
      await openDeskPart(page, "kanban");
      await expect(page.getByTestId("coordinator-board")).toBeVisible();
      await expect(strip).toHaveCount(0);
      if (phone(page)) {
        await page.getByTestId("desk-view-back").click();
        for (const view of ["needs", "queue"]) {
          await page.getByTestId("desk-menu").click();
          await page.getByTestId(`desk-open-${view}`).click();
          await expect(page.getByTestId("desk-view-back")).toBeVisible();
          await expect(strip).toHaveCount(0);
          await page.getByTestId("desk-view-back").click();
        }
      }
      await openDeskPart(page, "children");
      await expect(page.getByTestId("coordinator-children")).toBeVisible();
      await expect(strip).toHaveCount(0);
      await worker(page, "u1");
      await page.getByTestId("child-row-u1").click();
      await expect(page.getByTestId("child-transcript")).toBeVisible();
      await whole(page.getByTestId("composer-box"));
      expect(await below(page)).toEqual([]);
      await expect(strip).toHaveCount(0);
      // All sessions has none either (3069 FR-207).
      await openAllSessions(page);
      await expect(strip).toHaveCount(0);
    });

    test("E2 attach, commands, mode, effort, model, expand and send work by pointer, each within two presses", async ({ page }) => {
      await desk(page);
      const small = phone(page);
      const row = page.getByTestId("composer-actions");
      await expect(page.getByTestId("composer-box").getByTestId("composer-actions")).toBeVisible();
      await expect(row.getByRole("button")).toHaveCount(small ? 3 : 7);
      await expect(field(page)).toHaveAttribute("placeholder", "Tell alpha what to do next…");
      // One line: the chips and Send have the same middle.
      const middle = async (id: string) => box(page.getByTestId(id)).then((at) => at.y + at.height / 2);
      expect(Math.abs((await middle("composer-send")) - (await middle("model-chip")))).toBeLessThanOrEqual(1);
      const press = async (id: string) => {
        if (small) await page.getByTestId("composer-menu").click();
        await page.getByTestId(small ? `composer-menu-${id}` : `composer-${id}`).click();
      };
      const chooser = page.waitForEvent("filechooser");
      await press("attach");
      await (await chooser).setFiles(picture);
      await expect(page.getByTestId("composer-notes").getByTestId("composer-picture")).toHaveCount(1);
      await page.getByRole("button", { name: "Remove a.png" }).click();
      await expect(page.getByTestId("composer-picture")).toHaveCount(0);
      await press("commands");
      await expect(page.getByTestId("composer-notes").getByTestId("command-palette")).toBeVisible();
      await field(page).fill("");
      if (small) {
        await page.getByTestId("composer-menu").click();
        await page.getByTestId("composer-menu-mode").click();
        await page.getByTestId("composer-menu-mode-plan").click();
        await page.getByTestId("composer-menu").click();
        await expect(page.getByTestId("composer-menu-mode")).toContainText("Mode: Plan");
        await page.getByTestId("composer-menu-effort").click();
        await page.getByTestId("composer-menu-effort-high").click();
        await page.getByTestId("composer-menu").click();
        await expect(page.getByTestId("composer-menu-effort")).toContainText("Effort: High");
        await page.keyboard.press("Escape");
      } else {
        for (const [chip, value, name] of [["mode", "plan", "Mode: Plan"], ["effort", "high", "Effort: High"]] as const) {
          await page.getByTestId(`${chip}-chip`).click();
          await page.getByTestId(`${chip}-chip-${value}`).click();
          await expect(page.getByTestId(`${chip}-chip`)).toHaveAccessibleName(name);
        }
      }
      await expect(page.getByTestId("model-chip")).toHaveText(small ? "Default" : "Model: Default");
      await page.getByTestId("model-chip").click();
      await page.getByTestId("model-chip-opus").click();
      await expect(page.getByTestId("model-chip")).toHaveAccessibleName("Model: Opus");
      await press("expand");
      await page.getByTestId("large-editor").getByRole("textbox").fill("from the editor");
      await page.getByTestId("large-editor-done").click();
      await expect(field(page)).toHaveValue("from the editor");
      await page.getByTestId("composer-send").click();
      await expect(field(page)).toHaveValue("");
      await expect(page.getByTestId("transcript-scroll")).toContainText("from the editor");
      expect(await fits(page)).toBe(true);
    });

    test("E3 the same seven work by keyboard alone", async ({ page, browserName }) => {
      // Safari leaves buttons out of the Tab order unless the user turns it on.
      const tab = browserName === "webkit" ? "Alt+Tab" : "Tab";
      await desk(page);
      const small = phone(page);
      const to = async (id: string) => {
        await field(page).focus();
        for (let i = 0; i < 10 && !(await page.getByTestId(id).evaluate((n) => n === document.activeElement || n.contains(document.activeElement))); i += 1) await page.keyboard.press(tab);
        await expect(page.getByTestId(id)).toBeFocused();
      };
      const item = async (id: string) => {
        await menuHasFocus(page.getByTestId(id));
        for (let i = 0; i < 10 && !(await page.getByTestId(id).evaluate((n) => n === document.activeElement || n.contains(document.activeElement))); i += 1) await page.keyboard.press(tab);
        await page.keyboard.press("Enter");
      };
      const press = async (id: string) => {
        await to(small ? "composer-menu" : `composer-${id}`);
        await page.keyboard.press("Enter");
        if (small) await item(`composer-menu-${id}`);
      };
      const chooser = page.waitForEvent("filechooser");
      await press("attach");
      await (await chooser).setFiles(picture);
      await expect(page.getByTestId("composer-picture")).toHaveCount(1);
      await press("commands");
      await expect(page.getByTestId("command-palette")).toBeVisible();
      await field(page).focus();
      await page.keyboard.press("Backspace");
      for (const [kind, value, name] of [["mode", "plan", "Mode: Plan"], ["effort", "high", "Effort: High"]] as const) {
        await to(small ? "composer-menu" : `${kind}-chip`);
        await page.keyboard.press("Enter");
        if (small) await item(`composer-menu-${kind}`);
        await item(small ? `composer-menu-${kind}-${value}` : `${kind}-chip-${value}`);
        if (small) {
          // The keyboard is back on "+", which says the new choice.
          await expect(page.getByTestId("composer-menu")).toBeFocused();
          await page.keyboard.press("Enter");
          await expect(page.getByTestId(`composer-menu-${kind}`)).toContainText(name);
          await page.keyboard.press("Escape");
          await expect(page.getByTestId("composer-menu")).toBeFocused();
        } else await expect(page.getByTestId(`${kind}-chip`)).toHaveAccessibleName(name);
      }
      await to("model-chip");
      await page.keyboard.press("Enter");
      await item("model-chip-opus");
      await expect(page.getByTestId("model-chip")).toHaveAccessibleName("Model: Opus");
      await press("expand");
      await expect(page.getByTestId("large-editor")).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(page.getByTestId("large-editor")).toHaveCount(0);
      await field(page).focus();
      await page.keyboard.type("by keyboard");
      await to("composer-send");
      await page.keyboard.press("Enter");
      await expect(field(page)).toHaveValue("");
      await expect(page.getByTestId("transcript-scroll")).toContainText("by keyboard");
    });
  });

// 3069 US2: the status is one line under All sessions; a press opens the connection, the daemons and each
// plan reading once.
const line = (page: Page) => page.getByTestId("desk-status-line");
const panel = (page: Page) => page.getByTestId("desk-status-panel");
const readings = (page: Page) => panel(page).locator('[data-testid^="desk-status-plan-"]');
/** Eight daemons online of 27, all with one reading; the two of the fixture stay without one. */
async function eightOnOnePlan(page: Page): Promise<void> {
  const reading = plan(420);
  for (let i = 0; i < 25; i += 1) {
    await daemon(page, `x${i}`, i < 6 ? "online" : "offline", `daemon ${i}`);
    if (i < 6) await mock(page, "setPlanUsage", `x${i}`, reading);
  }
  for (const id of ["d1", "d2"]) await mock(page, "setPlanUsage", id, reading);
}
/** What axe finds in the open panel. */
const axePanel = async (page: Page) => (await new AxeBuilder({ page }).include('[data-testid="desk-status-popover"]').analyze()).violations.map((v) => v.id);

for (const size of [WIDE, PHONE])
  test(`US2.1-2 SC-004 eight daemons on one plan: one line, and the panel says the plan once, at ${size.width}`, async ({ page }) => {
    await page.setViewportSize(size);
    await desk(page, eightOnOnePlan);
    if (phone(page)) {
      await expect(page.getByTestId("desk-status")).toHaveCount(0);
      await openMenu(page);
    }
    await whole(line(page));
    await expect(page.getByTestId("desk-status-connection")).toHaveText("Connected");
    await expect(page.getByTestId("desk-status-daemons")).toHaveText("8 of 27");
    await expect(page.getByTestId("desk-status-plan")).toHaveText("Plan 42%");
    expect((await box(line(page))).height).toBeLessThanOrEqual(40);
    const entry = await box(page.getByTestId("all-sessions-entry"));
    expect((await box(line(page))).y).toBeGreaterThanOrEqual(entry.y + entry.height);
    await expect(panel(page)).toHaveCount(0);
    await line(page).click();
    await expect(page.getByTestId("desk-status-panel-connection")).toHaveText("Connected");
    await expect(page.getByTestId("desk-status-panel-daemons")).toHaveText("8 of 27 daemons online");
    await expect(readings(page)).toHaveCount(1);
    await expect(readings(page)).toContainText("Plan, shared by 8 daemons");
    await expect(readings(page)).toContainText(/5-hour: 42% · resets .+/);
    await expect(readings(page)).toContainText("weekly: 10%");
    await expect(readings(page)).toHaveAccessibleName(/workstation.*daemon 5|daemon 0.*workstation/);
    await whole(panel(page));
    expect(await fits(page)).toBe(true);
  });

test("A6 the open status panel stays in the window as readings arrive", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await desk(page);
  await line(page).click();
  await expect(panel(page)).toBeVisible();
  // Each hands its reading over as it comes online: four plans, so the panel grows well past its first height.
  for (let i = 0; i < 4; i += 1) {
    await mock(page, "setPlanUsage", `x${i}`, plan(420 + i * 100));
    await daemon(page, `x${i}`, "online", `daemon ${i}`);
  }
  await expect(readings(page)).toHaveCount(4);
  const dialog = page.getByTestId("desk-status-popover");
  await expect.poll(async () => (await box(dialog)).y + (await box(dialog)).height).toBeLessThanOrEqual(WIDE.height);
  expect((await box(dialog)).y).toBeGreaterThanOrEqual(0);
  // It stands on its line, and does not cover it.
  const top = (await box(line(page))).y;
  expect((await box(dialog)).y + (await box(dialog)).height).toBeLessThanOrEqual(top);
});

test("US2.3-4 two readings give two entries and the higher percentage; a warning is said in words", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await desk(page, async (p) => {
    await mock(p, "setPlanUsage", "d1", plan(420));
    await mock(p, "setPlanUsage", "d2", plan(610));
  });
  const closed = page.getByTestId("desk-status-plan");
  await expect(closed).toHaveText("Plan 61%");
  await line(page).click();
  await expect(readings(page)).toHaveCount(2);
  await expect(page.getByTestId("desk-status-plan-d1")).toContainText("Plan, workstation");
  await expect(page.getByTestId("desk-status-plan-d2")).toContainText("Plan, build-box");
  await page.keyboard.press("Escape");
  const muted = await closed.evaluate((n) => getComputedStyle(n).color);
  // The mock hands a reading over as the daemon comes online.
  await mock(page, "setPlanUsage", "d1", plan(850));
  await daemon(page, "d1", "offline");
  await daemon(page, "d1", "online");
  await expect(closed).toHaveText("Plan 85% · near the limit");
  expect(await closed.evaluate((n) => getComputedStyle(n).color)).not.toBe(muted);
  await expect(line(page)).toHaveAccessibleName(/Plan 85% · near the limit/);
  // An offline daemon's reading is not one of them.
  await daemon(page, "d1", "offline");
  await expect(closed).toHaveText("Plan 61%");
  await expect(page.getByTestId("desk-status-daemons")).toHaveText("1 of 2");
});

test("US2.5 a lost connection says only Not connected, and the rest returns without a reload", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await desk(page, (p) => mock(p, "setPlanUsage", "d1", plan(420)));
  await expect(page.getByTestId("desk-status-plan")).toBeVisible();
  await mock(page, "dropConnection");
  await expect(page.getByTestId("desk-status-connection")).toHaveText("Not connected");
  await expect(page.getByTestId("desk-status-daemons")).toHaveCount(0);
  await expect(page.getByTestId("desk-status-plan")).toHaveCount(0);
  await line(page).click();
  await expect(page.getByTestId("desk-status-panel-connection")).toHaveText("Not connected");
  await expect(page.getByTestId("desk-status-panel-daemons")).toHaveCount(0);
  await expect(readings(page)).toHaveCount(0);
  await page.keyboard.press("Escape");
  await field(page).fill("written while away");
  await expect(page.getByTestId("composer-send")).toBeDisabled();
  await expect(page.getByTestId("composer-notes")).toContainText("Prompts cannot be sent while disconnected.");
  await mock(page, "restoreConnection");
  await expect(page.getByTestId("desk-status-daemons")).toHaveText("2 of 2");
  await expect(page.getByTestId("desk-status-plan")).toBeVisible();
  await expect(field(page)).toHaveValue("written while away");
});

for (const scheme of ["light", "dark"] as const)
  test(`US2.2 US2.6 the line works by keyboard, Escape and a press outside close the panel (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.setViewportSize(WIDE);
    await desk(page, (p) => mock(p, "setPlanUsage", "d1", plan(850)));
    await line(page).focus();
    await page.keyboard.press("Enter");
    await expect(panel(page)).toBeVisible();
    await expect(line(page)).toHaveAttribute("aria-expanded", "true");
    // The panel has faded in before its colours are read.
    await expect.poll(() => axePanel(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(panel(page)).toHaveCount(0);
    await expect(line(page)).toBeFocused();
    await line(page).click();
    await expect(panel(page)).toBeVisible();
    await page.mouse.click(700, 300);
    await expect(panel(page)).toHaveCount(0);
    await expect(line(page)).toBeFocused();
  });

test("US2.7 the collapsed list's mark says all of it and opens the same panel, and All sessions keeps its count", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await desk(page, (p) => mock(p, "setPlanUsage", "d1", plan(420)));
  await page.getByTestId("nav-toggle").click();
  const mark = page.getByTestId("desk-status-mark");
  await whole(mark);
  await expect(page.getByTestId("rail-badge-all-sessions")).toHaveText("13");
  await expect(page.getByTestId("rail-destination-all-sessions")).toHaveAccessibleName("All sessions, 13 wait for you");
  await expect(mark).toHaveAccessibleName(/Connected.*2 of 2 daemons[\s\S]*Plan.*42%/);
  await mark.hover();
  await expect(page.getByTestId("tooltip")).toContainText("2 of 2 daemons");
  await mark.click();
  await expect(page.getByTestId("desk-status-panel-daemons")).toHaveText("2 of 2 daemons online");
  await expect(readings(page)).toContainText("5-hour: 42%");
  await whole(panel(page));
  await page.keyboard.press("Escape");
  await expect(panel(page)).toHaveCount(0);
  await expect(mark).toBeFocused();
  await mock(page, "setPlanUsage", "d1", plan(850));
  await mock(page, "dropConnection");
  await expect(mark).toHaveAccessibleName(/Not connected$/);
  await mock(page, "restoreConnection");
  await expect(mark).toHaveAccessibleName(/near the limit/);
});

for (const [size, presses] of [[WIDE, 1], [{ width: 1024, height: 800 }, 2], [PHONE, 2]] as const)
  test(`E8 another coordinator's question and the waiting sessions open within ${presses} at ${size.width}`, async ({ page }) => {
    await page.setViewportSize(size);
    await desk(page);
    await ask(page, "q9", { coordinator: "coord-2" });
    if (phone(page)) await openMenu(page);
    await expect(page.getByTestId("coordinator-row-badge-beta")).toHaveText("1");
    await expect(page.getByTestId("all-sessions-entry")).toContainText("13 wait for you");
    await page.getByTestId("coordinator-row-beta").click();
    await expect(page.getByTestId("question-q9")).toBeInViewport({ ratio: 1 });
    if (phone(page)) await openMenu(page);
    await page.getByTestId("all-sessions-entry").click();
    // A phone's bar has the filters in one control (3069 FR-012).
    if (phone(page)) await page.getByTestId("session-filter").click();
    await expect(page.getByTestId("session-filter-needs-you")).toHaveText("Needs you 13");
    if (phone(page)) await page.keyboard.press("Escape");
    await expect(page.getByTestId("overview-session").first()).toBeInViewport();
  });

test("E9 the phone's menu button is marked while something waits elsewhere, and not for the selected coordinator", async ({ page }) => {
  await page.setViewportSize(PHONE);
  await desk(page);
  const mark = page.getByTestId("nav-toggle-mark");
  const button = page.getByTestId("nav-toggle");
  await expect(mark).toBeVisible();
  await expect(button).toHaveAccessibleName("Open navigation, something waits for you");
  for (const id of WAITING) await remove(page, "session", id);
  await expect(mark).toHaveCount(0);
  await expect(button).toHaveAccessibleName("Open navigation");
  await ask(page, "q1");
  await expect(page.getByTestId("desk-needs-badge")).toHaveText("1");
  await expect(mark).toHaveCount(0);
  await ask(page, "q2", { coordinator: "coord-2" });
  await expect(mark).toBeVisible();
  await ask(page, "q2", { coordinator: "coord-2", status: "answered", answered_by: { kind: "coordinator" }, answer: "next" });
  await expect(mark).toHaveCount(0);
});

for (const locale of ["en", "pl"])
  test(`E10 at 320 px nothing scrolls sideways, with long coordinator, model and daemon names (${locale})`, async ({ page }) => {
    const long = "a coordinator whose name is much longer than the row it is in";
    await page.setViewportSize({ width: 320, height: 700 });
    await startInLocale(page, locale);
    await desk(page, async (p) => {
      for (const id of ["d1", "d2"]) {
        await daemon(p, id, "online", "a daemon whose name is much longer than the list");
        await mock(p, "setPlanUsage", id, plan(850));
      }
    }, `/?mock-coordinators=${encodeURIComponent(long)},beta`);
    await push(page, "session", { id: "d1-p1-l1-s1", locationId: "d1-p1-l1", name: "session 1", kind: "structured", state: "working", model: "claude-a-model-with-a-very-long-name-20991231" });
    await expect(page.getByTestId("model-chip")).toHaveAccessibleName(/very-long-name/);
    const inside = await box(page.getByTestId("composer-box"));
    for (const id of ["composer-menu", "model-chip", "composer-send"]) {
      const at = await box(page.getByTestId(id));
      expect(at.x, id).toBeGreaterThanOrEqual(inside.x);
      expect(at.x + at.width, id).toBeLessThanOrEqual(inside.x + inside.width);
    }
    expect(await page.getByTestId("composer-actions").evaluate((n) => n.scrollWidth <= n.clientWidth)).toBe(true);
    expect(await fits(page)).toBe(true);
    await openMenu(page);
    await whole(page.getByTestId("desk-status-connection"));
    // Both in one reading: the drawer may still be sliding in.
    const over = await page.getByTestId("modal-drawer").evaluate((drawer) => drawer.querySelector('[data-testid="desk-status"]')!.getBoundingClientRect().right - drawer.getBoundingClientRect().right);
    expect(over).toBeLessThanOrEqual(0.5);
    expect(await fits(page)).toBe(true);
  });

test("E11 a half-written message keeps its text and focus when the box changes form", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await desk(page);
  await field(page).click();
  await page.keyboard.type("half a messge");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("ArrowLeft");
  await expect(page.getByTestId("mode-chip")).toBeVisible();
  // Less the list beside it: the narrow form.
  await page.setViewportSize({ width: 760, height: 900 });
  await expect(page.getByTestId("composer-menu")).toBeVisible();
  await expect(page.getByTestId("mode-chip")).toHaveCount(0);
  await expect(field(page)).toBeFocused();
  await page.keyboard.type("a");
  await expect(field(page)).toHaveValue("half a message");
  await page.setViewportSize(WIDE);
  await expect(page.getByTestId("mode-chip")).toBeVisible();
  await expect(field(page)).toBeFocused();
  await expect(field(page)).toHaveValue("half a message");
});

for (const size of [{ width: 375, height: 667 }, PHONE])
  test(`E12 with a question waiting on a phone, what the message box has to say is in view, at ${size.width}x${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await desk(page);
    await ask(page, "q1", LONG_QUESTION);
    await worker(page, "u1");
    const area = page.getByTestId("desk-item-area");
    await expect(area).toBeVisible();
    const boxed = page.getByTestId("composer-box");
    await whole(boxed);
    const item = await box(area);
    const settled = async () => {
      await whole(boxed);
      expect(await box(area)).toEqual(item);
    };
    await mock(page, "refuseNextPrompt");
    await field(page).fill("refused");
    await page.getByTestId("composer-send").click();
    await whole(page.getByTestId("composer-failed"));
    await expect(field(page)).toHaveValue("refused");
    await settled();
    await page.getByTestId("composer-send").click();
    await expect(page.getByTestId("composer-failed")).toHaveCount(0);
    await dropFile(page, "notes.txt", "aGVsbG8=", "text/plain");
    await whole(page.getByTestId("composer-attach-refused"));
    await settled();
    await dropFile(page, picture.name, picture.buffer.toString("base64"), picture.mimeType);
    await whole(page.getByTestId("composer-picture"));
    await settled();
    await page.getByRole("button", { name: "Remove a.png" }).click();
    await field(page).fill("/");
    const rows = page.getByTestId("command-palette").getByRole("menuitem");
    await expect(rows.first()).toBeVisible();
    await field(page).press("ArrowUp");
    await expect(rows.last()).not.toHaveCSS("background-color", "rgba(0, 0, 0, 0)");
    await whole(rows.last());
    await settled();
    await field(page).press("ArrowDown");
    await whole(rows.first());
    await field(page).fill("");
    await settled();
    expect(await fits(page)).toBe(true);
  });

for (const size of [WIDE, { width: 1920, height: 1080 }, PHONE])
  test(`E13 the message box fills its pane, prose keeps its reading width, at ${size.width}x${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await desk(page);
    // WebKit can give no box for an element that is not steady yet. Polled, not `toBeVisible`: the notes can be empty.
    const steady = async (id: string) => {
      let at = null as Awaited<ReturnType<Locator["boundingBox"]>>;
      await expect.poll(async () => (at = await page.getByTestId(id).boundingBox()), { message: id }).not.toBeNull();
      return at!;
    };
    const filled = async (pane: string, padding = 30) => {
      const view = await steady("transcript-view");
      const around = await steady(pane);
      for (const id of ["composer-notes", "composer-box"]) {
        const at = await steady(id);
        expect(Math.abs(at.x - view.x), id).toBeLessThanOrEqual(1);
        expect(Math.abs(at.width - view.width), id).toBeLessThanOrEqual(1);
      }
      // The pane less its padding, on the desk 15 px at each side.
      expect(Math.abs(view.width - (around.width - padding))).toBeLessThanOrEqual(1);
      // The reading width is the prose's alone (3069 FR-201).
      for (const block of await page.getByTestId("transcript-scroll").getByTestId("md-prose").all()) expect((await block.boundingBox())?.width ?? 0).toBeLessThanOrEqual(720);
      return view.width;
    };
    const open = await filled("coordinator-chat");
    if (!phone(page)) {
      await page.getByTestId("nav-toggle").click();
      await expect.poll(async () => (await box(page.getByTestId("transcript-view"))).width).toBeGreaterThan(open);
      await filled("coordinator-chat");
    }
    await worker(page, "u1");
    await openDeskPart(page, "children");
    await page.getByTestId("child-row-u1").click();
    await expect(page.getByTestId("child-transcript")).toBeVisible();
    await filled("child-transcript");
    await openAllSessions(page);
    // The first one of the tree is an agent session; the coordinator's own.
    if (phone(page)) await openMenu(page);
    else await page.getByTestId("nav-toggle").click();
    await page.getByTestId("session-row").first().click();
    await expect(field(page)).toHaveAttribute("placeholder", "Tell alpha what to do next…");
    await expect(page.getByTestId("composer-box")).toBeVisible();
    await filled("session-content", 0);
    // The page's own padding: 20 px at each side, on a phone 10.
    const pane = await box(page.getByTestId("content-pane"));
    expect(pane.width - (await box(page.getByTestId("composer-box"))).width).toBeLessThanOrEqual(42);
  });

test("E14 a full desk in a low window keeps the whole message box in view", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 420 });
  await desk(page);
  const boxed = page.getByTestId("composer-box");
  await expect(page.getByTestId("desk-side")).toBeVisible();
  // At rest.
  await whole(boxed);
  // Only the connection lost.
  await mock(page, "dropConnection");
  await expect(page.getByTestId("connection-banner")).toBeVisible();
  await whole(boxed);
  await expect(page.getByTestId("transcript-banner")).toHaveCount(0);
  await mock(page, "restoreConnection");
  await expect(page.getByTestId("connection-banner")).toHaveCount(0);
  // A send refused, then the connection lost too.
  await mock(page, "refuseNextPrompt");
  await field(page).fill("refused");
  await page.getByTestId("composer-send").click();
  await expect(page.getByTestId("composer-failed")).toBeInViewport();
  await whole(boxed);
  await mock(page, "dropConnection");
  await expect(page.getByTestId("connection-banner")).toBeVisible();
  await whole(boxed);
  await expect(page.getByTestId("composer-failed")).toBeInViewport();
});

for (const size of [{ width: 844, height: 390 }, { width: 667, height: 375 }, { width: 1024, height: 420 }])
  test(`E14 in a window as low as a phone on its side, a notice and Send, or a command and the field, are in view, at ${size.width}x${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await desk(page);
    const send = page.getByTestId("composer-send");
    // A running worker: its row above the chat has room here since the header rows went (3069), and the
    // message box stays whole under it.
    await worker(page, "u1");
    await expect(page.getByTestId("coordinator-tab-children")).toBeVisible();
    await whole(page.getByTestId("desk-workers-summary"));
    // At rest.
    await whole(page.getByTestId("composer-box"));
    await mock(page, "refuseNextPrompt");
    await field(page).fill("refused");
    await send.click();
    /** In view, and not cut by the area it scrolls in. */
    const shows = async (l: Locator) => {
      await whole(l);
      await whole(send);
    };
    await shows(page.getByTestId("composer-failed"));
    await expect(field(page)).toHaveValue("refused");
    await send.click();
    await expect(page.getByTestId("composer-failed")).toHaveCount(0);
    await dropFile(page, "notes.txt", "aGVsbG8=", "text/plain");
    await shows(page.getByTestId("composer-attach-refused"));
    await field(page).fill("/");
    const rows = page.getByTestId("command-palette").getByRole("menuitem");
    await expect(rows.first()).toBeVisible();
    await field(page).press("ArrowUp");
    // While one types, the box shows the field (but for a part of its padding below the line): Send is one scroll away.
    const line = () => expect(field(page)).toBeInViewport({ ratio: 0.8 });
    await whole(rows.last());
    await line();
    await field(page).press("ArrowDown");
    await whole(rows.first());
    await line();
    // The longest reason, of two lines in the narrowest of the three.
    await field(page).fill("/mcp");
    await whole(page.getByTestId("command-row-mcp"));
    await line();
  });

test("E15 Commands opened from its chip leaves neither its tip nor its focus ring, as the chip is off then", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await desk(page);
  const chip = page.getByTestId("composer-commands");
  await page.getByTestId("composer-attach").focus();
  await chip.focus();
  await expect(page.getByTestId("tooltip")).toHaveText("Slash commands");
  await expect(chip).toHaveCSS("outline-style", "solid");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("command-palette")).toBeVisible();
  await expect(chip).toBeDisabled();
  await field(page).click();
  await page.mouse.move(700, 300);
  await expect(page.getByTestId("tooltip")).toHaveCount(0);
  await expect(chip).not.toHaveCSS("outline-style", "solid");
});

test("the seven controls show in the row at 1280x800, with the list and the right column", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await desk(page);
  await expect(page.getByTestId("desk-side")).toBeVisible();
  await expect(page.getByTestId("composer-menu")).toHaveCount(0);
  await expect(page.getByTestId("composer-actions").getByRole("button")).toHaveCount(7);
});

// #3001 in #3030's message box (ledger D17).
const WAITS = Array.from({ length: 20 }, (_, i) => ({ id: i + 1, text: `waiting ${i + 1}`, pictures: [] }));
/** The coordinator's session gets this turn, hold and queue. */
const input = (page: Page, stop: "none" | "asked" | "overdue" | null, hold = false, queue: object[] = []) =>
  mock(page, "setSessionInput", "d1-p1-l1-s1", { turn: stop ? { phase: "busy", turn: 7, stop } : { phase: "idle" }, hold, queue });

for (const size of [WIDE, { width: 1280, height: 800 }, PHONE, { width: 320, height: 640 }])
  test(`#3001: Stop is in the box's row beside Send, and a turn changes nothing else of the box, at ${size.width}x${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await desk(page);
    const boxed = page.getByTestId("composer-box");
    await whole(boxed);
    const rest = await box(boxed);
    const send = await box(page.getByTestId("composer-send"));
    await input(page, "none");
    const stop = page.getByRole("button", { name: "Stop", exact: true });
    await whole(stop);
    const at = await box(stop);
    expect(Math.abs(at.y + at.height / 2 - send.y - send.height / 2)).toBeLessThanOrEqual(1);
    expect(at.x + at.width).toBeLessThanOrEqual(send.x);
    expect(await box(boxed)).toEqual(rest);
    await input(page, "asked");
    await expect(stop).toHaveCount(0);
    await whole(page.getByText("Stopping…", { exact: true }));
    expect(await box(boxed)).toEqual(rest);
    expect(await box(page.getByTestId("composer-send"))).toEqual(send);
    expect(await fits(page)).toBe(true);
  });

// #3104: an endless animation in the bar makes WebKit without a GPU repaint the whole window on every frame.
test("#3104: nothing in the top bar animates while the desk's turn runs", async ({ page }) => {
  await page.setViewportSize(WIDE);
  await desk(page);
  await input(page, "none");
  await expect(page.getByTestId("status-pill")).toHaveText(/Running/);
  const animated = () => page.evaluate(() => document.getAnimations().filter((a) => (a.effect as KeyframeEffect).target?.closest('[data-testid="top-app-bar"]')).length);
  expect(await animated()).toBe(0);
});

// A machine's font, a language or a model's name makes the row's words wider: no width of them lets a turn add a line.
// #3102: a test for each name, as one sweep of all three is over a minute and a half in WebKit on a CI runner.
for (const size of [WIDE, { width: 1280, height: 800 }, { width: 1024, height: 768 }, PHONE])
  for (const name of ["", "claude-with-a-long-name", "claude-a-model-with-a-very-long-name-20991231".repeat(3)])
  test(`#3001: with words of any width a turn moves nothing of the box, and Stop covers no choice, at ${size.width}x${size.height}, ${name ? `a model name of ${name.length} letters` : "no model"}`, async ({ page }) => {
    test.slow();
    await page.setViewportSize(size);
    await desk(page);
    const boxed = page.getByTestId("composer-box");
    const model = page.getByTestId("model-chip");
    const control = page.getByTestId("composer-actions").locator('[data-testid="turn-stop"], [data-testid="turn-stopping"]');
    const chips = async () => Promise.all((await page.getByTestId("composer-actions").getByRole("button").all()).slice(0, phone(page) ? 1 : 4).map(box));
    await whole(boxed);
    if (name) {
      await push(page, "session", { id: "d1-p1-l1-s1", locationId: "d1-p1-l1", name: "session 1", kind: "structured", state: "working", model: name });
      await expect(model).toHaveAccessibleName(new RegExp(name));
    }
    for (let spacing = 0; spacing <= 3; spacing += 0.25) {
      await page.evaluate((px) => {
        const style = document.getElementById("wider") ?? document.head.appendChild(Object.assign(document.createElement("style"), { id: "wider" }));
        style.textContent = `[data-testid="composer-actions"] * { letter-spacing: ${px}px !important; }`;
      }, spacing);
      const at = `${spacing}px between the letters, model "${name}"`;
      await input(page, null);
      await expect(control).toHaveCount(0);
      const rest = [await box(boxed), await box(page.getByTestId("composer-send")), ...(await chips())];
      for (const stop of ["none", "asked"] as const) {
        await input(page, stop);
        await expect(control).toHaveCount(1);
        await expect(async () => {
          expect([await box(boxed), await box(page.getByTestId("composer-send")), ...(await chips())], at).toEqual(rest);
          const [m, c] = [await box(model), await box(control)];
          expect(m.x + m.width, at).toBeLessThanOrEqual(c.x);
          expect(m.width, at).toBeGreaterThan(30);
        }).toPass({ timeout: 10_000 });
      }
    }
    expect(await fits(page)).toBe(true);
  });

for (const size of [{ width: 844, height: 390 }, { width: 667, height: 375 }, { width: 1024, height: 420 }])
  test(`#3001: in a window as low as a phone on its side a queue or an overdue turn leaves Send whole, at ${size.width}x${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await desk(page);
    const send = page.getByTestId("composer-send");
    await input(page, null, true, WAITS);
    await expect(page.getByTestId("queue-list")).toHaveCount(0);
    await whole(page.getByRole("button", { name: "20 messages wait" }));
    await whole(send);
    // On hold: its button is in view, or one scroll away.
    await page.getByRole("button", { name: "Send queued" }).scrollIntoViewIfNeeded();
    await whole(page.getByRole("button", { name: "Send queued" }));
    await whole(send);
    // A turn that does not stop has the folded card's place.
    await input(page, "overdue", true, WAITS);
    await expect(page.getByTestId("queue-card")).toHaveCount(0);
    await whole(page.getByText("The turn has not stopped yet."));
    await page.getByRole("button", { name: "Stop again" }).scrollIntoViewIfNeeded();
    await whole(page.getByRole("button", { name: "Stop again" }));
    await whole(send);
    // What the composer says has it too.
    await input(page, "none", false, WAITS);
    await mock(page, "refuseNextPrompt");
    await field(page).fill("refused");
    await send.click();
    await whole(page.getByTestId("composer-failed"));
    await whole(send);
  });

test("#3001: beside a refused send a long queue gives way before the conversation's last lines", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await desk(page);
  await input(page, "none", false, WAITS);
  await mock(page, "refuseNextPrompt");
  await field(page).fill("refused");
  await page.getByTestId("composer-send").click();
  await whole(page.getByTestId("composer-failed"));
  await whole(page.getByTestId("composer-box"));
  await expect(page.getByTestId("queue-row").first()).toBeInViewport();
  expect((await box(page.getByTestId("transcript-scroll"))).height).toBeGreaterThanOrEqual(95);
});

for (const size of [{ width: 1280, height: 720 }, { width: 1280, height: 800 }, { width: 1366, height: 650 }])
  test(`#3001: a waiting message is edited with its Save and the message box whole, at ${size.width}x${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await desk(page);
    await input(page, "none", false, WAITS);
    const fold = page.getByRole("button", { name: "20 messages wait" });
    const edit = page.getByRole("button", { name: "Edit message: waiting 2", exact: true });
    // A low view starts with the queue folded.
    await expect(fold.or(edit)).toBeVisible();
    if (await fold.isVisible()) await fold.click();
    await edit.click();
    await whole(page.getByLabel("Waiting message"));
    await whole(page.getByTestId("queue-edit-save"));
    await whole(page.getByTestId("queue-edit-cancel"));
    await whole(page.getByTestId("composer-box"));
    await page.getByLabel("Waiting message").fill("better");
    await page.getByTestId("queue-edit-save").click();
    await expect(page.getByTestId("queue-row").nth(1)).toContainText("better");
    await whole(page.getByTestId("composer-box"));
  });
