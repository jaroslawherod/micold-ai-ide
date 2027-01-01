// 3069 US1: one top bar that follows the screen. What it holds on the desk, a session and All sessions,
// that it stays one line with nothing overlapping, and that what the header rows held is reached from it.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { openAllSessions, openDeskPart, pushChange, signInToDesk, startInLocale, withDetails } from "./helpers";

const TWO = "/?mock-coordinators=alpha,beta";
const push = (page: Page, type: string, value: Record<string, unknown>) => pushChange(page, { kind: "upsert", entity: { type, value } });
/** A question and a worker: the bar then also holds the needs-you count and the Workers' number. */
async function busy(page: Page): Promise<void> {
  await push(page, "question", { request_id: "q1", coordinator: "coord-1", asker_session: "u1-s", asker_unit: "u1", subject: "Base?", body: "main or next", options: ["main", "next"], escalated: true, status: "pending", created_at: 1_700_000_000 });
  await push(page, "child", { unit: "u1", coordinator: "coord-1", project: "remote:github.com/acme-org/app", workspace: ["app"], state: "working", last_activity: 1_700_000_000, prs: [], ready_to_close: false });
}
const seedRun = (page: Page) => page.evaluate(() => (globalThis as unknown as { __micoldMock: { seedToolRun(s: string): void } }).__micoldMock.seedToolRun("coord-1-s"));
/** A structured session, opened from the tree of All sessions. */
async function openSession(page: Page): Promise<void> {
  await openAllSessions(page);
  const phone = page.viewportSize()!.width < 600;
  if (phone) await page.getByTestId("nav-toggle").click();
  await page.getByTestId("session-row").first().click();
  await expect(page.getByTestId("session-title")).toBeVisible();
}

/** What is wrong with the bar's one line: parts over each other, out of the window or cut, its name apart. */
const faults = (page: Page) =>
  page.getByTestId("top-app-bar").evaluate((bar) => {
    const out: string[] = [];
    const edge = bar.getBoundingClientRect();
    if (Math.round(edge.height) !== 48) out.push(`height ${edge.height}`);
    if (document.documentElement.scrollWidth > document.documentElement.clientWidth) out.push("the page scrolls sideways");
    const row = bar.querySelector('[data-testid="context-bar"]')!;
    const name = (el: Element) => el.getAttribute("data-testid") ?? el.querySelector("[data-testid]")?.getAttribute("data-testid") ?? el.textContent ?? "";
    for (const line of [bar, row]) {
      const parts = Array.from(line.children)
        .filter((el) => el.getAttribute("data-testid") !== "top-app-bar-line")
        .map((el) => ({ el, at: el.getBoundingClientRect() }))
        .filter((p) => p.at.width > 0)
        .sort((a, b) => a.at.left - b.at.left);
      for (const [i, p] of parts.entries()) {
        if (p.at.left < edge.left - 0.5 || p.at.right > edge.right + 0.5) out.push(`${name(p.el)} leaves the bar`);
        if (i > 0 && p.at.left < parts[i - 1]!.at.right - 0.5) out.push(`${name(p.el)} is over ${name(parts[i - 1]!.el)}`);
      }
    }
    for (const button of Array.from(bar.querySelectorAll('[role="button"], [role="tab"]'))) {
      const at = button.getBoundingClientRect();
      if (at.width > 0 && (at.right > edge.right + 0.5 || at.bottom > edge.bottom + 0.5 || at.top < edge.top - 0.5)) out.push(`${name(button)} is not in the line`);
    }
    return out;
  });

test("US1.1 SC-001 the chat starts right under the bar, which holds the coordinator's name, state and views", async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1000 });
  await signInToDesk(page, TWO);
  await seedRun(page);
  const bar = page.getByTestId("top-app-bar");
  await expect(bar.getByTestId("coordinator-name")).toHaveText("alpha");
  await expect(bar.getByTestId("coordinator-state")).toHaveText(/^(Running|Idle)$/);
  for (const tab of ["chat", "kanban", "children"]) await expect(bar.getByTestId(`coordinator-tab-${tab}`)).toBeVisible();
  const first = page.getByTestId("transcript-scroll").getByText("Hello from d1-p1-l1-s1");
  expect((await first.boundingBox())!.y).toBeLessThanOrEqual(80);
});

test("US1.2 Board and Workers in the bar change the content and are marked", async ({ page }) => {
  await signInToDesk(page, TWO);
  const fill = (tab: string) => page.getByTestId(`coordinator-tab-${tab}`).evaluate((n) => getComputedStyle(n.parentElement!).backgroundColor);
  const marked = async (tab: string) => {
    const others = await Promise.all(["chat", "kanban", "children"].filter((x) => x !== tab).map(fill));
    return others[0] === others[1] && (await fill(tab)) !== others[0];
  };
  await openDeskPart(page, "kanban");
  await expect(page.getByTestId("coordinator-board")).toBeVisible();
  await expect.poll(() => marked("kanban")).toBe(true);
  await openDeskPart(page, "children");
  await expect(page.getByTestId("coordinator-children")).toBeVisible();
  await expect.poll(() => marked("children")).toBe(true);
});

test("US1.3 a session's bar holds a way back, the path and the state", async ({ page }) => {
  await signInToDesk(page, TWO);
  await openSession(page);
  const bar = page.getByTestId("top-app-bar");
  await expect(bar.getByTestId("session-back")).toBeVisible();
  for (const part of ["breadcrumb-project", "breadcrumb-worktree", "session-title"]) await expect(bar.getByTestId(part)).toBeVisible();
  await expect(bar.getByTestId("bar-state")).toHaveText(/^(Running|Idle)$/);
  await bar.getByTestId("session-back").click();
  await expect(page.getByTestId("overview-pane")).toBeVisible();
});

test("US1.4 All sessions' filters are in the bar, counted, and each lists only its group", async ({ page }) => {
  await signInToDesk(page, TWO);
  await openAllSessions(page);
  const bar = page.getByTestId("top-app-bar");
  await expect(bar.getByTestId("sessions-title")).toHaveText("All sessions");
  for (const filter of ["all", "needs-you", "errors", "working", "idle"]) await expect(bar.getByTestId(`session-filter-${filter}`)).toHaveText(/ \d+$/);
  const chip = bar.getByTestId("session-filter-needs-you");
  const count = Number(/(\d+)$/.exec(await chip.innerText())![1]);
  await chip.click();
  await expect(page.getByTestId("overview-session")).toHaveCount(count);
});

test("US1.5 US1.6 the details control and the menu hold what the header rows held", async ({ page }) => {
  await signInToDesk(page, TWO);
  await withDetails(page, async () => {
    for (const part of ["coordinator-projects", "coordinator-choices", "transcript-usage"]) await expect(page.getByTestId(part)).toBeVisible();
    await expect(page.getByTestId("transcript-usage")).toContainText(/tool call.*subagent/);
    await expect(page.getByRole("switch", { name: "Raw events" })).toBeVisible();
  });
  await page.getByTestId("desk-menu").click();
  for (const action of ["coordinator-edit", "coordinator-remove", "restart-session-action", "end-session-action"]) await expect(page.getByTestId(action)).toBeVisible();
});

for (const scheme of ["light", "dark"] as const)
  test(`the open details panel passes axe (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await signInToDesk(page, TWO);
    await busy(page);
    await withDetails(page, async () => {
      // The panel has faded in before its colours are read.
      await expect.poll(async () => (await new AxeBuilder({ page }).include('[data-testid="bar-details-panel"]').analyze()).violations.map((v) => v.id)).toEqual([]);
    });
    expect((await new AxeBuilder({ page }).include('[data-testid="top-app-bar"]').analyze()).violations.map((v) => v.id)).toEqual([]);
  });

test("SC-003 the bar's controls work by keyboard", async ({ page }) => {
  await signInToDesk(page, TWO);
  const press = async (id: string) => {
    await page.getByTestId(id).focus();
    await expect(page.getByTestId(id)).toBeFocused();
    await page.keyboard.press("Enter");
  };
  await press("bar-details");
  await expect(page.getByTestId("bar-details-panel")).toBeVisible();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("switch", { name: "Raw events" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("bar-details")).toBeFocused();
  await press("coordinator-tab-kanban");
  await expect(page.getByTestId("coordinator-board")).toBeVisible();
  await press("desk-menu");
  await expect(page.getByTestId("coordinator-edit")).toBeVisible();
});

for (const locale of ["en", "pl"])
  for (const width of [600, 800, 1440, 1920])
    test(`US1.8 SC-002 one line with nothing overlapping on the desk, a session and All sessions at ${width} (${locale})`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await startInLocale(page, locale);
      await signInToDesk(page, TWO);
      await busy(page);
      await expect(page.getByTestId("desk-needs-badge").or(page.getByTestId("desk-side")).first()).toBeVisible();
      await expect.poll(() => faults(page), { message: "desk" }).toEqual([]);
      // The name is shown, if cut.
      expect((await page.getByTestId("coordinator-name").boundingBox())!.width).toBeGreaterThanOrEqual(30);
      await openSession(page);
      await expect.poll(() => faults(page), { message: "session" }).toEqual([]);
      await page.getByTestId("session-back").click();
      await expect(page.getByTestId("overview-pane")).toBeVisible();
      await expect.poll(() => faults(page), { message: "All sessions" }).toEqual([]);
    });

test("US1.7 a phone's bar holds the menu button, the home mark, the screen and its menu on one line", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await signInToDesk(page, TWO);
  await busy(page);
  const bar = page.getByTestId("top-app-bar");
  for (const part of ["nav-toggle", "home-link", "coordinator-name", "desk-needs-badge", "bar-details", "desk-menu"]) await expect(bar.getByTestId(part)).toBeInViewport({ ratio: 0.99 });
  for (const gone of ["coordinator-tab-kanban", "settings-open", "account-menu"]) await expect(page.getByTestId(gone)).toHaveCount(0);
  expect(await faults(page)).toEqual([]);
  await page.getByTestId("desk-menu").click();
  for (const entry of ["desk-open-board", "desk-open-workers", "settings-open", "sign-out"]) await expect(page.getByTestId(entry)).toBeVisible();
  await page.keyboard.press("Escape");
  await openSession(page);
  for (const part of ["nav-toggle", "home-link", "session-back", "session-title", "bar-details", "session-menu"]) await expect(bar.getByTestId(part)).toBeVisible();
  expect(await faults(page)).toEqual([]);
  await page.getByTestId("session-back").click();
  for (const part of ["nav-toggle", "home-link", "sessions-title", "session-filter", "bar-menu"]) await expect(bar.getByTestId(part)).toBeVisible();
  expect(await faults(page)).toEqual([]);
});

test("US1.9 a coordinator that is not running says its own state", async ({ page }) => {
  await signInToDesk(page, TWO);
  await push(page, "coordinator", { id: "coord-1", name: "alpha", projects: ["remote:github.com/acme-org/app"], runtime: { attempts: 1, state: "failed", cause: "session_ended" } });
  await expect(page.getByTestId("top-app-bar").getByTestId("coordinator-state")).toHaveText("failed");
});

// 3069, review round 1.
test("B6 the Workers view carries the number of unfinished workers, also in the collapsed control", async ({ page }) => {
  await signInToDesk(page, TWO);
  await busy(page);
  await expect(page.getByTestId("coordinator-tab-children")).toHaveText("Workers 1");
  await openDeskPart(page, "children");
  await page.setViewportSize({ width: 620, height: 800 });
  await expect(page.getByTestId("bar-views")).toHaveText("Workers 1");
});

for (const [scheme, fill] of [["light", "rgb(213, 229, 221)"], ["dark", "rgb(42, 58, 52)"]] as const)
  test(`B3 the chosen view segment has the chips' selected fill (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await signInToDesk(page, TWO);
    await expect.poll(() => page.getByTestId("coordinator-tab-chat").evaluate((n) => getComputedStyle(n.parentElement!).backgroundColor)).toBe(fill);
  });

for (const width of [320, 390])
  test(`B2 a phone's desk views keep the state and the details at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await signInToDesk(page, TWO);
    await busy(page);
    for (const view of ["needs", "board", "workers", "queue"]) {
      await page.getByTestId("desk-menu").click();
      await page.getByTestId(`desk-open-${view}`).click();
      for (const part of ["desk-view-back", "coordinator-state", "bar-details", "desk-menu"]) await expect(page.getByTestId("top-app-bar").getByTestId(part)).toBeInViewport({ ratio: 0.99 });
      expect(await faults(page)).toEqual([]);
      await page.getByTestId("desk-view-back").click();
    }
  });

test("A1 a phone keeps the path: said in the details panel, its links in the menu", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await signInToDesk(page, TWO);
  await openSession(page);
  await expect(page.getByTestId("breadcrumb-worktree")).toHaveCount(0);
  await withDetails(page, async () => {
    await expect(page.getByTestId("bar-path")).toContainText("›");
  });
  await page.getByTestId("session-menu").click();
  await expect(page.getByTestId("breadcrumb-project")).toBeVisible();
  await page.getByTestId("breadcrumb-worktree").click();
  await expect(page.getByTestId("changes-view")).toBeVisible();
});

test("A6 the details panel does not outlive a resize", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await signInToDesk(page, TWO);
  await page.getByTestId("bar-details").click();
  // Faded in, with the keyboard (the panel or its first control): what comes after renders an open panel again.
  await expect.poll(() => page.getByTestId("bar-details-panel").evaluate((n) => n.contains(document.activeElement))).toBe(true);
  await page.waitForTimeout(500);
  await seedRun(page);
  await push(page, "coordinator", { id: "coord-1", name: "alpha renamed", projects: ["remote:github.com/acme-org/app"], runtime: { attempts: 0, state: "running", session: "coord-1-s" } });
  await page.setViewportSize({ width: 700, height: 800 });
  await expect(page.getByTestId("bar-details-panel")).toHaveCount(0);
});

test("#3307 opening and closing the details panel never widens a phone's page", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.setViewportSize({ width: 390, height: 844 });
  await signInToDesk(page, TWO);
  // The width of the page at every frame from here on.
  await page.evaluate(() => {
    const w = globalThis as unknown as { __widest: number };
    const frame = () => {
      w.__widest = Math.max(w.__widest, document.documentElement.scrollWidth);
      requestAnimationFrame(frame);
    };
    w.__widest = 0;
    frame();
  });
  const panel = page.getByTestId("bar-details-panel");
  await page.getByTestId("bar-details").click();
  // Opened and faded in: what it holds has the keyboard.
  await expect.poll(() => panel.evaluate((n) => n.contains(document.activeElement))).toBe(true);
  await expect.poll(async () => (await panel.boundingBox())!.width).toBeGreaterThan(280);
  await page.keyboard.press("Escape");
  await expect(panel).toHaveCount(0);
  expect(await page.evaluate(() => (globalThis as unknown as { __widest: number }).__widest)).toBe(390);
});
