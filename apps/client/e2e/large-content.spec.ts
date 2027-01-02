// #2370 and #2557: the tab stays responsive with working sessions, a large diff and a large message.
// Before the fix the working sessions' pulse ran script on every frame, a 10 000-line diff was mounted
// whole and rendered again for every change of any session, and so was a 300 KB message. The counts
// are what a regression would move by an order of magnitude; the times leave a slow runner room.
import { expect, test, type Page } from "@playwright/test";
import { createCoordinator, signIn, signInToDesk } from "./helpers";

const SESSION = "d1-p1-l1-s1";

type Mock = Record<"seedLargeDiff" | "seedLargeMessage" | "setSessionMemoryState" | "seedHistory", (...args: unknown[]) => void>;

const mock = (page: Page, hook: keyof Mock, ...args: unknown[]) =>
  page.evaluate(([h, a]) => (globalThis as unknown as { __micoldMock: Mock }).__micoldMock[h as keyof Mock](...(a as unknown[])), [hook, args] as const);

const elements = (page: Page) => page.evaluate(() => document.getElementsByTagName("*").length);

async function openLargeDiff(page: Page) {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signIn(page);
  await mock(page, "seedLargeDiff", 10_000);
  await page.getByTestId("sidebar-tree").getByRole("button", { name: "Show changes of feature-2" }).first().click();
  await page.getByTestId("changed-file").filter({ hasText: "src/app.ts" }).click();
  await expect(page.getByTestId("diff-line-added").first()).toContainText("value1 ");
}

test("working sessions pulse without running script", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium", "script time is read through Chromium's protocol");
  await signIn(page);
  // The mock's sessions include working ones, whose glyph pulses.
  const glyph = page.getByTestId("session-row").first().getByTestId("state-glyph");
  const opacities = new Set<string>();
  await expect.poll(async () => opacities.add(await glyph.evaluate((g) => getComputedStyle(g).opacity)).size).toBeGreaterThan(1);
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("Performance.enable");
  const scripted = async () => (await cdp.send("Performance.getMetrics")).metrics.find((m) => m.name === "ScriptDuration")!.value;
  const before = await scripted();
  await page.waitForTimeout(3_000);
  // A pulse driven by script took about 0.25 s of these 3 s.
  expect((await scripted()) - before).toBeLessThan(0.05);
});

test("a 10 000-line diff mounts what is looked at, and a change elsewhere leaves it alone", async ({ page }) => {
  await openLargeDiff(page);
  expect(await elements(page)).toBeLessThan(8_000);
  const each = await page.evaluate(async (session) => {
    const control = (globalThis as unknown as { __micoldMock: Mock }).__micoldMock;
    const start = performance.now();
    for (let i = 0; i < 5; i++) {
      control.setSessionMemoryState(session, { waitingForMemory: i % 2 === 0 });
      await new Promise<void>((done) => requestAnimationFrame(() => setTimeout(done, 0)));
    }
    return (performance.now() - start) / 5;
  }, SESSION);
  // Over a second each before.
  expect(each).toBeLessThan(250);
  // The rest is there as text, and is mounted in full once scrolled to.
  const last = page.getByTestId("diff-deferred").last();
  await expect(last).toContainText("value10000 ");
  await last.scrollIntoViewIfNeeded();
  await expect(page.getByTestId("diff-line-added").filter({ hasText: "value10000 " })).toBeVisible();
});

test("a 300 KB message is mounted in parts", async ({ page }) => {
  await signIn(page);
  await mock(page, "seedLargeMessage", SESSION, 300_000);
  await page.getByTestId("session-row").first().click();
  const scroll = page.getByTestId("transcript-scroll");
  // The end is mounted in full, not left as source.
  await scroll.evaluate((s) => (s.scrollTop = s.scrollHeight));
  const end = scroll.getByText("The end of the large reply.");
  await expect(end).toBeInViewport();
  expect(await end.evaluate((e) => e.closest('[data-testid="md-deferred"]'))).toBeNull();
  await expect.poll(() => scroll.getByTestId("md-deferred").count()).toBeGreaterThan(30);
  expect(await scroll.getByTestId("md-table").count()).toBeLessThan(400);
});

test("reading back up a large message, the text stays put as parts above are mounted", async ({ page }) => {
  await signIn(page);
  await mock(page, "seedLargeMessage", SESSION, 60_000);
  await page.getByTestId("session-row").first().click();
  // As Safari, which keeps no scroll position itself as content above changes height.
  await page.addStyleTag({ content: "* { overflow-anchor: none !important }" });
  const scroll = page.getByTestId("transcript-scroll");
  await expect(scroll.getByTestId("md-deferred").first()).toBeAttached();
  await scroll.evaluate((s) => (s.scrollTop = s.scrollHeight));
  const parts = await scroll.getByTestId("md-deferred").count();
  const worst = await scroll.evaluate(async (s) => {
    const settle = () => new Promise((done) => setTimeout(done, 200));
    await settle();
    let moved = 0;
    let measured = 0;
    for (let steps = 0; steps < 30 && s.scrollTop > 0; steps++) {
      // A mounted line of text in the lower half of the view, followed through one step up.
      const box = s.getBoundingClientRect();
      const line = Array.from(s.querySelectorAll('[dir="auto"]')).find((e) => {
        const top = e.getBoundingClientRect().top;
        return top > box.top + box.height / 2 && top < box.bottom && !e.closest('[data-testid="md-deferred"]');
      });
      const before = line?.getBoundingClientRect().top;
      const step = Math.min(600, s.scrollTop);
      s.scrollTop -= step;
      await settle();
      if (!line?.isConnected) continue;
      measured++;
      moved = Math.max(moved, Math.abs(line.getBoundingClientRect().top - before! - step));
    }
    return { moved, measured };
  });
  expect(await scroll.getByTestId("md-deferred").count()).toBeLessThan(parts);
  expect(worst.measured).toBeGreaterThan(0);
  // Thousands of px before.
  expect(worst.moved).toBeLessThan(20);
  // The browser's own anchoring is off only while a part is being mounted.
  expect(await scroll.evaluate((s) => s.style.overflowAnchor)).toBe("");
});

// #3549: a long history is shown a page at a time. With 500 finished workers the view held 19 000
// elements once they were shown.
test("500 finished workers and merged pull requests mount a page of each", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signInToDesk(page);
  await createCoordinator(page, "history");
  await mock(page, "seedHistory", 500);
  await page.getByTestId("coordinator-tab-children").click();
  await page.getByTestId("children-finished-toggle").click();
  await expect(page.getByTestId("child-line-history-500")).toBeVisible();
  await expect(page.getByTestId("child-line-history-1")).toHaveCount(0);
  expect(await elements(page)).toBeLessThan(3_000);
  await expect(page.getByTestId("children-older")).toContainText("480");
});
