// 2174 T009 (US1; FR-001, FR-003, SC-001, SC-006): the triage Overview in three browsers. Tab reaches
// every card and session line with a visible focus ring, Enter and Space open what they show.
// 3069 US7: cards as tall as their content, nothing under the list, and the status in the sidebar.
import { expect, test, type Page } from "@playwright/test";
import { signIn } from "./helpers";

const active = (page: Page) =>
  page.evaluate(() => {
    const el = document.activeElement as HTMLElement | null;
    const s = el ? getComputedStyle(el) : null;
    return { id: el?.getAttribute("data-testid") ?? "", label: el?.getAttribute("aria-label") ?? "", ring: !!s && (s.outlineStyle !== "none" || s.boxShadow !== "none") };
  });

test("Tab reaches every card and session line with a visible focus ring", async ({ page, browserName }) => {
  const tab = browserName === "webkit" && process.platform === "darwin" ? "Alt+Tab" : "Tab";
  await signIn(page);
  const cards = await page.getByTestId("overview-card-open").count();
  const lines = await page.getByTestId("overview-session").count();
  expect(cards).toBe(30);
  expect(lines).toBe(64);
  // A card with parallel runs has its count badge in the tab order too (#1956 FR-007).
  const counts = await page.getByTestId("card-runs").count();
  expect(counts).toBeGreaterThan(0);
  const stops = cards + counts + lines;
  await page.getByTestId("overview-card-open").first().focus();
  const seen = new Set<string>();
  let card = "";
  for (let i = 0; i < stops; i += 1) {
    const now = await active(page);
    expect(now.id).toMatch(/^(overview-(card-open|session)|card-runs)$/);
    expect(now.ring).toBe(true);
    // Two counts can read the same: a count is told apart by the card it sits on.
    if (now.id === "overview-card-open") card = now.label;
    seen.add(now.id === "card-runs" ? `${now.id}:${card}` : `${now.id}:${now.label}`);
    await page.keyboard.press(tab);
  }
  expect(seen.size).toBe(stops);
});

test("Enter on a session line opens the session, Space on a card opens its Changes", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("overview-session").first().focus();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\?session=/);
  await expect(page.getByTestId("session-title")).toBeVisible();
  await page.goBack();
  await page.getByTestId("overview-card-open").first().focus();
  await page.keyboard.press("Space");
  await expect(page.getByTestId("changes-header")).toBeVisible();
});

const box = async (page: Page, id: string) => (await page.getByTestId(id).boundingBox())!;

test("each card is as tall as its content and the next one follows it after the gap, at every width (3069 FR-206)", async ({ page }) => {
  for (const width of [1920, 1280]) {
    await page.setViewportSize({ width, height: 900 });
    await signIn(page);
    await expect(page.getByTestId("overview-card").first()).toBeVisible();
    await expect.poll(async () => page.getByTestId("overview-card").first().evaluate((el) => getComputedStyle(el).position)).toBe("absolute");
    const cards = await page.getByTestId("overview-card").evaluateAll((els) =>
      els.map((el) => {
        const r = el.getBoundingClientRect();
        const content = el.lastElementChild!.getBoundingClientRect();
        // Less the card's own hairline border, top and bottom.
        return { x: Math.round(r.x), top: r.top, bottom: r.bottom, spare: (el as HTMLElement).clientHeight - content.height };
      }),
    );
    expect(cards).toHaveLength(30);
    for (const c of cards) expect(Math.abs(c.spare)).toBeLessThanOrEqual(1);
    // In a column, the gap under a card is the grid's, except where a group's header comes between.
    const headers = await page.locator('[data-testid^="triage-group-"]').evaluateAll((els) => els.map((el) => el.getBoundingClientRect().top));
    let pairs = 0;
    for (const x of new Set(cards.map((c) => c.x))) {
      const column = cards.filter((c) => c.x === x).sort((a, b) => a.top - b.top);
      for (let i = 1; i < column.length; i += 1) {
        const [above, below] = [column[i - 1]!, column[i]!];
        if (headers.some((top) => top >= above.bottom && top < below.top)) continue;
        expect(below.top - above.bottom, `column ${x}`).toBeCloseTo(16, 0);
        pairs += 1;
      }
    }
    expect(pairs).toBeGreaterThan(10);
  }
});

test("no bar lies under All sessions or a session opened from it; the status is at the sidebar's foot (3069 SC-204)", async ({ page }) => {
  await signIn(page);
  /** How many boxes with something in them start under the content pane. */
  const below = () =>
    page.evaluate(() => {
      const pane = document.querySelector('[data-testid="content-pane"]')!;
      const end = pane.getBoundingClientRect().bottom;
      return window.innerHeight - end;
    });
  for (const width of [1920, 1280, 600, 390]) {
    await page.setViewportSize({ width, height: 800 });
    await expect(page.getByTestId("status-bar")).toHaveCount(0);
    expect(await below()).toBeLessThanOrEqual(0);
  }
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(page.getByTestId("desk-status-connection")).toHaveText("Connected");
  const drawer = await box(page, "drawer");
  const line = await box(page, "desk-status-line");
  expect(line.y + line.height).toBeGreaterThan(drawer.y + drawer.height - 30);
  await page.getByTestId("desk-status-line").click();
  await expect(page.getByTestId("desk-status-panel-daemons")).toHaveText(/^\d+ of \d+ daemons? online$/);
  await page.keyboard.press("Escape");
  await page.getByTestId("session-row").first().click();
  await expect(page.getByTestId("session-title")).toBeVisible();
  await expect(page.getByTestId("status-bar")).toHaveCount(0);
  await expect(page.getByTestId("desk-status-line")).toBeVisible();
  // Collapsed, the rail carries the status' mark, which opens the same panel.
  await page.getByRole("button", { name: "Hide navigation" }).click();
  await page.getByTestId("desk-status-mark").click();
  await expect(page.getByTestId("desk-status-panel")).toBeVisible();
});

test("on a phone the drawer carries the status", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await signIn(page);
  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("desk-status-connection")).toHaveText("Connected");
});

// #2381 M5.8 (T064): the card grid on theme A, with its daemons online and offline.
for (const [state, query] of [["online", ""], ["offline", "?mock-daemons=offline"]] as const) {
  test(`cards are outlined surfaces in one grid, daemons ${state}`, async ({ page }) => {
    if (query) {
      await page.goto(`/sessions${query}`);
      await page.getByRole("button", { name: /GitHub/ }).click();
    } else await signIn(page);
    const card = page.getByTestId("overview-card").first();
    await expect(card).toBeVisible();
    const surface = await card.evaluate((el) => {
      const s = getComputedStyle(el.firstElementChild as Element);
      return { border: s.borderTopWidth, radius: s.borderTopLeftRadius, height: (el.firstElementChild as HTMLElement).offsetHeight - (el as HTMLElement).offsetHeight };
    });
    // The surface fills its grid cell, so cards of a row are equally tall.
    expect(surface).toEqual({ border: "1px", radius: "10px", height: 0 });
    if (query) await expect(page.getByTestId("card-stale").first()).toBeVisible();
  });
}
