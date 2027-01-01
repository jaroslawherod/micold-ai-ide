// Smoke test of the web client against the mock export (#1735, FR-018, FR-019, SC-002, SC-006):
// sign-in, sidebar, Overview, an order-stable state change, the locale switch and its persistence,
// web storage, the keyboard path, accessibility, narrow and zoomed widths, and reduced motion.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { openSettings, pushChange, signIn } from "./helpers";

const rowNames = (page: Page) => page.getByTestId("session-row").evaluateAll((rows) => rows.map((r) => r.getAttribute("aria-label")));

test("sign-in shows the sidebar and the Overview", async ({ page }) => {
  await signIn(page);
  await expect(page.getByTestId("project-header").first()).toBeVisible();
  await expect(page.getByTestId("overview-card")).toHaveCount(30);
  await expect(page).toHaveTitle("Micold");
});

// SC-002. The time is one re-render of the page, so it is CPU time: one sample next to the other tests read
// 101 to 135 ms on a CI runner, against a median of 49 ms alone (#3045). So the check takes the median of
// several changes, and CI runs `@latency` in Chromium by itself (one worker).
const SAMPLES = 11; // odd: a middle value, and the last change leaves the row in the error state

/** Pushes `state` for the first session and resolves with the time until its row's label says so. */
const timeStateChange = (page: Page, state: string, label: string) =>
  page.evaluate(
    ({ state, label }) =>
      new Promise<number>((resolve, reject) => {
        const row = document.querySelector('[data-testid="session-row"]');
        if (!row) return reject(new Error("no session row"));
        const start = performance.now();
        const timeout = setTimeout(() => reject(new Error("the indicator did not change within 1 s")), 1000);
        new MutationObserver((_, obs) => {
          if (row.getAttribute("aria-label") !== label) return;
          obs.disconnect();
          clearTimeout(timeout);
          resolve(performance.now() - start);
        }).observe(row, { attributes: true, subtree: true, characterData: true, childList: true });
        (globalThis as unknown as { __micoldMock: { pushChange(c: unknown): void } }).__micoldMock.pushChange({
          kind: "session-state",
          sessionId: "d1-p1-l1-s1",
          state,
        });
      }),
    { state, label },
  );

test("a state change reaches the indicator within 100 ms and keeps every row in place", { tag: "@latency" }, async ({ page, browserName }) => {
  await signIn(page);
  const before = await rowNames(page);
  expect(before[0]).toBe("session 1, Working");
  const elapsed: number[] = [];
  for (let i = 0; i < SAMPLES; i += 1) {
    const [state, label] = i % 2 === 0 ? ["error", "session 1, Error"] : ["working", "session 1, Working"];
    elapsed.push(await timeStateChange(page, state, label));
  }
  const median = [...elapsed].sort((a, b) => a - b)[(SAMPLES - 1) / 2]!;
  // SC-002's 100 ms is measured in Chromium, the reference browser; the other engines check the order only.
  if (browserName === "chromium") expect(median, `samples (ms): ${elapsed.map(Math.round).join(", ")}`).toBeLessThan(100);
  const after = await rowNames(page);
  expect(after).toEqual(["session 1, Error", ...before.slice(1)]);
});

test("the locale switches at runtime and persists across a reload", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "appearance");
  await page.getByRole("radio", { name: "Polski" }).click();
  await expect(page.locator("html")).toHaveAttribute("lang", "pl");
  await expect(page.getByRole("radio", { name: "Polski" })).toBeChecked();
  await page.reload();
  // The session is in memory only, so the reload signs out; the locale stays.
  await expect(page.locator("html")).toHaveAttribute("lang", "pl");
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByRole("radio", { name: "Polski" })).toBeChecked();
});

test("web storage and cookies hold no token after sign-in", async ({ page, context }) => {
  await signIn(page);
  const stored = await page.evaluate(() =>
    [localStorage, sessionStorage].flatMap((s) => Object.keys(s).map((k) => `${k}=${s.getItem(k)}`)),
  );
  const cookies = (await context.cookies()).map((c) => `${c.name}=${c.value}`);
  for (const entry of [...stored, ...cookies]) expect(entry).not.toMatch(/token/i);
});

test("the keyboard reaches sign-in, the locale control in Settings and the sidebar with a visible focus", async ({ page, browserName }) => {
  // WebKit on macOS moves Tab focus to links and fields only (Option+Tab reaches every control); on
  // Linux, where CI runs, and with the explicit tabindex react-native-web sets, Tab reaches them.
  const tab = browserName === "webkit" && process.platform === "darwin" ? "Alt+Tab" : "Tab";
  await page.goto("/");
  await expect(page.getByRole("button", { name: /GitHub/ })).toBeVisible();
  // The bound covers every stop before the tree: the header, the attention list (the mock's 12 waiting
  // sessions need the user, 2174 FR-002) and, in Firefox, the sidebar's scroll container.
  const focusTo = async (name: RegExp) => {
    for (let i = 0; i < 40; i += 1) {
      await page.keyboard.press(tab);
      const label = await page.evaluate(() => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent ?? "");
      if (name.test(label)) return;
    }
    throw new Error(`Tab never reached ${name}`);
  };
  await focusTo(/GitHub/);
  const ring = await page.evaluate(() => {
    const s = getComputedStyle(document.activeElement as Element);
    return s.outlineStyle !== "none" || s.boxShadow !== "none";
  });
  expect(ring).toBe(true);
  await page.keyboard.press("Enter");
  // The main screen is the coordinator desk; the sidebar is one press away, in "All sessions" (#2989).
  await expect(page.getByTestId("desk")).toBeVisible();
  await focusTo(/^All sessions/);
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("sidebar")).toBeVisible();
  // The language control is in Settings › Appearance (2174 FR-014), reached from the top app bar.
  await focusTo(/^Settings$/);
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("settings-page")).toBeVisible();
  // The tabs are one stop: an arrow key moves along them and Enter opens (#3109).
  await focusTo(/^Account$/);
  await page.keyboard.press("ArrowRight");
  await expect(page.getByTestId("settings-section-appearance")).toBeFocused();
  await page.keyboard.press("Enter");
  await focusTo(/^Polski$/);
  await page.keyboard.press("Enter");
  await expect(page.locator("html")).toHaveAttribute("lang", "pl");
  while (new URL(page.url()).pathname.startsWith("/settings")) await page.goBack();
  await expect(page.getByTestId("sidebar")).toBeVisible();
  // The sidebar tree is one tab stop, its first row (2174 SC-003).
  await focusTo(/^workstation, /);
});

// One test per screen: eight scans in one test sat at the 30 s test timeout on a loaded Firefox runner
// (axe is slow there), so each screen gets its own budget and a failure names the screen.
const axeTags = ["wcag2a", "wcag2aa"];
const noViolations = async (page: Page) => expect((await new AxeBuilder({ page }).withTags(axeTags).analyze()).violations).toEqual([]);

test("the sign-in screen has no axe violations", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("button", { name: /GitHub/ })).toBeVisible();
  await noViolations(page);
});

test("the home screen has no axe violations", async ({ page }) => {
  await signIn(page);
  await expect(page.getByTestId("sidebar")).toBeVisible();
  await noViolations(page);
});

// The Settings page (#2061 M5d, 2174 FR-013), with the Jira token and label mapping fields shown.
test("the Settings integrations section has no axe violations", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "integrations");
  await page.getByRole("switch", { name: "Jira" }).first().click();
  await expect(page.getByLabel(/^Jira API token for /).first()).toBeVisible();
  await noViolations(page);
});

for (const section of ["account", "appearance", "tokens"]) {
  test(`the Settings ${section} section has no axe violations`, async ({ page }) => {
    await signIn(page);
    await openSettings(page, section);
    await expect(page.getByTestId(`settings-body-${section}`)).toBeVisible();
    if (section === "tokens") await expect(page.getByLabel("GitHub token").first()).toBeVisible();
    await noViolations(page);
  });
}

/** Records how far the page scrolls sideways in every frame it draws; the returned read gives the most. */
async function sidewaysInAnyFrame(page: Page): Promise<() => Promise<number>> {
  await page.addInitScript(() => {
    const w = window as unknown as { __sideways: number };
    w.__sideways = 0;
    const frame = () => {
      const root = document.documentElement;
      if (root) w.__sideways = Math.max(w.__sideways, root.scrollWidth - root.clientWidth);
      requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  });
  return () => page.evaluate(() => (window as unknown as { __sideways: number }).__sideways);
}

for (const [what, width] of [
  ["300 px", 300],
  ["200 percent zoom of 1280 px", 640],
] as const) {
  test(`no horizontal scroll at ${what}`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    // The top bar is fitted from measured widths: the frames before they arrive count too (#3407).
    const sideways = await sidewaysInAnyFrame(page);
    await signIn(page);
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    expect(overflow).toBeLessThanOrEqual(0);
    expect(await sideways()).toBeLessThanOrEqual(0);
  });
}

test.describe("reduced motion", () => {
  test.use({ reducedMotion: "reduce" });
  test("a working session's glyph does not pulse", async ({ page }) => {
    await signIn(page);
    const glyph = page.getByTestId("session-row").first().getByTestId("state-glyph");
    const samples: string[] = [];
    for (let i = 0; i < 4; i += 1) {
      samples.push(await glyph.evaluate((g) => getComputedStyle(g).opacity));
      await page.waitForTimeout(200);
    }
    expect(new Set(samples)).toEqual(new Set(["1"]));
  });
});

test("the mock feed changes the Overview card state too", async ({ page }) => {
  await signIn(page);
  await pushChange(page, { kind: "session-state", sessionId: "d1-p1-l1-s1", state: "idle" });
  await expect(page.getByTestId("session-row").first()).toHaveAttribute("aria-label", "session 1, Idle");
});
