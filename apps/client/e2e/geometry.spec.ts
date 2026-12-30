// Layout parity on all three engines (#2381 M4): what the pixel diff cannot cover across browsers.
// Structure only, no pixels: the regions exist, nothing overflows the page horizontally, long tree
// names do not widen the sidebar. Assertions for L1 regions that M5 has not built yet are added by the
// M5 PR that builds them. Uses the screens of e2e/visual/screens.ts.
import { expect, test, type Page } from "@playwright/test";
import { openScreen, screens, variants } from "./visual/screens";

const keyScreens = screens.filter((s) => ["overview", "session-transcript", "changes-worktree", "settings-appearance"].includes(s.name));

for (const v of variants) {
  test.describe(`geometry ${v.label}`, () => {
    test.use({ viewport: { width: v.width, height: v.height }, colorScheme: v.scheme, reducedMotion: "reduce" });
    for (const screen of keyScreens) {
      test(`${screen.name} has no horizontal page overflow`, async ({ page }) => {
        await openScreen(page, screen, v.width < 600);
        const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        expect(overflow).toBeLessThanOrEqual(0);
      });
    }
  });
}

test.describe("regions at 1280", () => {
  test.use({ viewport: { width: 1280, height: 800 }, reducedMotion: "reduce" });
  test("the top bar spans the width and the sidebar stays a narrow column", async ({ page }) => {
    await openScreen(page, screens.find((s) => s.name === "overview")!, false);
    const bar = (await page.getByTestId("top-app-bar").boundingBox())!;
    expect(bar.width).toBeGreaterThanOrEqual(1279);
    const drawer = (await page.getByTestId("drawer").boundingBox())!;
    expect(drawer.width).toBeGreaterThan(150);
    expect(drawer.width).toBeLessThan(480);
  });
});

// #3127: the app frame's regions, under the top bar: the side column (drawer, or the rail it collapses to)
// at the start edge, the content pane in the rest; a phone has the content pane alone and a modal drawer.
const box = async (page: Page, id: string) => (await page.getByTestId(id).boundingBox())!;
async function expectColumnAndPane(page: Page, column: "drawer" | "rail") {
  const [bar, side, pane] = [await box(page, "top-app-bar"), await box(page, column), await box(page, "content-pane")];
  expect(side.x).toBe(0);
  expect(side.y).toBe(bar.y + bar.height);
  expect(side.y + side.height).toBe(800);
  expect(pane.x).toBe(side.width);
  expect(pane.y).toBe(side.y);
  expect(pane.height).toBe(side.height);
  expect(pane.x + pane.width).toBe(1280);
}

test.describe("the frame at 1280", () => {
  test.use({ viewport: { width: 1280, height: 800 }, reducedMotion: "reduce" });
  test("has the drawer beside the content pane, and the rail once collapsed", async ({ page }) => {
    await openScreen(page, screens.find((s) => s.name === "overview")!, false);
    await expectColumnAndPane(page, "drawer");
    await page.getByTestId("nav-toggle").click();
    await expect(page.getByTestId("drawer")).toHaveCount(0);
    await expectColumnAndPane(page, "rail");
    expect((await box(page, "rail")).width).toBeLessThanOrEqual(80);
    const tile = page.getByTestId("rail-destination-overview");
    const fill = () => tile.evaluate((el) => getComputedStyle(el).backgroundColor);
    const selected = await fill();
    expect(selected).not.toBe("rgba(0, 0, 0, 0)");
    await tile.hover();
    expect(await fill()).toBe(selected);
    const other = page.getByTestId("rail-destination-coordinators");
    const rest = () => other.evaluate((el) => getComputedStyle(el).backgroundColor);
    expect(await rest()).toBe("rgba(0, 0, 0, 0)");
    await other.hover();
    await expect.poll(rest).not.toBe("rgba(0, 0, 0, 0)");
  });
});

test.describe("the frame at 390", () => {
  test.use({ viewport: { width: 390, height: 800 }, reducedMotion: "reduce" });
  test("is the content pane alone, with the drawer over it on demand", async ({ page }) => {
    await openScreen(page, screens.find((s) => s.name === "overview")!, true);
    await expect(page.getByTestId("rail")).toHaveCount(0);
    await expect(page.getByTestId("drawer")).toHaveCount(0);
    const pane = await box(page, "content-pane");
    expect([pane.x, pane.width]).toEqual([0, 390]);
    await page.getByTestId("nav-toggle").click();
    await expect(page.getByTestId("modal-drawer")).toBeVisible();
    await expect.poll(async () => (await box(page, "modal-drawer")).x).toBe(0);
  });
});

// #2381 M5.7: the sign-in card, and the token dialog's long command and configuration lines.
for (const width of [1280, 390]) {
  test.describe(`setup screens at ${width}`, () => {
    test.use({ viewport: { width, height: 800 }, reducedMotion: "reduce" });
    test("the sign-in card is centred and at most 400 px wide", async ({ page }) => {
      await openScreen(page, screens.find((s) => s.name === "sign-in")!, width < 600);
      const card = (await page.getByTestId("sign-in-card").boundingBox())!;
      expect(card.width).toBeLessThanOrEqual(400);
      expect(card.width).toBeGreaterThanOrEqual(Math.min(400, width - 40));
      expect(Math.abs(card.x - (width - card.x - card.width))).toBeLessThanOrEqual(1);
    });
    test("a refused sign-in says why, with the retry", async ({ page }) => {
      await openScreen(page, screens.find((s) => s.name === "sign-in")!, width < 600);
      await page.evaluate(() => (globalThis as unknown as { __micoldMock: { setSignInOutcome(o: string): void } }).__micoldMock.setSignInOutcome("uninvited"));
      await page.getByRole("button", { name: /GitHub/ }).click();
      await expect(page.getByText(/has not been invited/)).toBeVisible();
      await expect(page.getByRole("button", { name: "Try again" })).toBeVisible();
    });
  });
}

// 3069 FR-201 (was #2381 M5.3, a centred column): the conversation spans the pane, as the message box does
// (#3030 FR-017); its prose keeps the readable width (markdown.spec.ts).
for (const width of [1280, 1920]) {
  test(`the conversation spans the pane at ${width}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await openScreen(page, screens.find((s) => s.name === "session-transcript")!, false);
    const pane = (await page.getByTestId("transcript-view").boundingBox())!;
    const column = await page.getByTestId("transcript-scroll").evaluate((el) => {
      const box = el.firstElementChild!.getBoundingClientRect();
      return { x: box.x, width: box.width };
    });
    const composer = (await page.getByTestId("composer-scroll").boundingBox())!;
    expect(composer.width).toBe(pane.width);
    expect(composer.x).toBe(pane.x);
    expect(column.x).toBe(pane.x);
    // A classic scrollbar takes its width from the scroll view only.
    expect(pane.width - column.width).toBeLessThanOrEqual(20);
  });
}

// #2381 M5.4 (R-COMP-1, US4 scenario 2): Model, Mode, Effort and Attach are the same chip in one row with Send.
test("the composer's controls are one row at 1280", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openScreen(page, screens.find((s) => s.name === "session-transcript")!, false);
  const box = async (id: string) => (await page.getByTestId("composer-actions").getByTestId(id).boundingBox())!;
  const chips = await Promise.all(["model-chip", "mode-chip", "effort-chip", "composer-attach"].map(box));
  for (const chip of chips) expect([chip.y, chip.height]).toEqual([chips[0]!.y, chips[0]!.height]);
  const send = await box("composer-send");
  expect(chips[0]!.y).toBeGreaterThanOrEqual(send.y);
  expect(chips[0]!.y + chips[0]!.height).toBeLessThanOrEqual(send.y + send.height);
  await expect(page.getByTestId("composer-menu")).toHaveCount(0);
});

test("on a phone the conversation takes the pane's width", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 });
  await openScreen(page, screens.find((s) => s.name === "session-transcript")!, true);
  const pane = (await page.getByTestId("transcript-view").boundingBox())!;
  const composer = (await page.getByTestId("composer-scroll").boundingBox())!;
  expect(composer.width).toBe(pane.width);
  const column = await page.getByTestId("transcript-scroll").evaluate((el) => ({ width: el.firstElementChild!.getBoundingClientRect().width, scroller: el.clientWidth }));
  expect(column.width).toBe(column.scroller);
});

// #3001 (contracts/ui.md *Height*): the waiting messages and the turn never push the conversation or the composer away.
const QUEUE = Array.from({ length: 20 }, (_, i) => ({ id: i + 1, text: `waiting ${i + 1}`, pictures: [] }));
/** With `handed` half of the messages are sent now already (#3218). */
const setInput = (page: Page, session: string, stop: "none" | "overdue", handed = false) =>
  page.evaluate(
    ([s, q, st, h]) => (globalThis as unknown as { __micoldMock: { setSessionInput(s: unknown, i: unknown): void } }).__micoldMock.setSessionInput(s, { turn: { phase: "busy", turn: 7, stop: st }, hold: true, queue: q, handed: h }),
    [session, handed ? QUEUE.slice(10) : QUEUE, stop, handed ? QUEUE.slice(0, 10).map((m) => ({ ...m, when: "next_pause" })) : []] as const,
  );
const heightInView = (page: Page, id: string) =>
  page.getByTestId(id).evaluate((n) => {
    let { top, bottom } = n.getBoundingClientRect();
    for (let p = n.parentElement; p; p = p.parentElement) {
      if (getComputedStyle(p).overflowY === "visible") continue;
      const box = p.getBoundingClientRect();
      top = Math.max(top, box.top);
      bottom = Math.min(bottom, box.bottom);
    }
    return Math.min(bottom, window.innerHeight) - Math.max(top, 0);
  });

for (const width of [1280, 390])
  for (const stop of ["none", "overdue"] as const)
    test(`20 waiting messages at ${width} (stop ${stop}) leave the conversation and the composer in view`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await openScreen(page, screens.find((s) => s.name === "session-transcript")!, width < 600);
      await setInput(page, "d1-p1-l1-s1", stop);
      await expect(page.getByTestId("queue-row").first()).toBeInViewport({ ratio: 0.99 });
      expect((await page.getByTestId("queue-list").boundingBox())!.height).toBeLessThanOrEqual(200);
      await expect(page.getByTestId("composer-box")).toBeInViewport({ ratio: 0.99 });
      await expect(page.getByTestId("composer-actions")).toBeInViewport({ ratio: 0.99 });
      expect(await heightInView(page, "transcript-scroll")).toBeGreaterThanOrEqual(95);
      expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
    });

// #3218 (contracts/ui.md *Layout*): the handed-over messages and the waiting ones scroll together inside the card.
for (const width of [1280, 390])
  test(`10 handed-over and 10 waiting messages at ${width} scroll in one list, the composer in view`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await openScreen(page, screens.find((s) => s.name === "session-transcript")!, width < 600);
    await setInput(page, "d1-p1-l1-s1", "none", true);
    await expect(page.getByTestId("handed-row").first()).toBeInViewport({ ratio: 0.99 });
    const list = page.getByTestId("queue-list");
    expect((await list.boundingBox())!.height).toBeLessThanOrEqual(200);
    await page.getByTestId("queue-row").last().scrollIntoViewIfNeeded();
    await expect(page.getByTestId("queue-row").last()).toBeInViewport({ ratio: 0.99 });
    expect(await list.evaluate((n) => n.scrollTop)).toBeGreaterThan(0);
    await expect(page.getByTestId("queue-header")).toBeInViewport({ ratio: 0.99 });
    await expect(page.getByTestId("composer-box")).toBeInViewport({ ratio: 0.99 });
    expect(await heightInView(page, "transcript-scroll")).toBeGreaterThanOrEqual(95);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
  });

// The sidebar tree (#2381 M5.1): the levels differ by badge and guide line, rows and row buttons are
// compact, and the legend names the badges.
test("the tree marks its levels and keeps compact rows", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await openScreen(page, screens.find((s) => s.name === "overview")!, false);
  const tree = page.getByTestId("sidebar-tree");
  for (const level of ["daemon", "project", "worktree"]) await expect(tree.getByTestId(`level-badge-${level}`).first()).toBeVisible();
  await expect(tree.getByTestId("tree-guide").first()).toBeAttached();
  const session = (await tree.getByTestId("session-row").first().boundingBox())!;
  expect(session.height).toBeGreaterThanOrEqual(30);
  expect(session.height).toBeLessThan(40);
  const action = (await tree.getByTestId("location-new-session").first().boundingBox())!;
  expect(action.width).toBe(32);
  await expect(page.getByTestId("sidebar-legend")).toBeAttached();
});
