// #2277 T021 (US2, FR-008 to FR-011, SC-004, SC-005): Settings fills the window with no app sidebar;
// its back control and the browser's Back return to the page it was opened from; each section and
// group is a named region with a visible boundary; the section index stays in place and marks the
// current section; a project's Git author group is one index pick away; no horizontal scroll from 360
// to 1920 px; Tab follows the visual order; axe finds no contrast or ARIA fault in light and dark.
// #2381 M5.6: the cards fill the width as a grid, their groups in columns; the index is a row of tabs.
// Runs in chromium, firefox and webkit.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { signIn } from "./helpers";

const SECTIONS = ["account", "appearance", "projects", "coordinators", "daemons", "integrations", "tokens"];
const APP = "remote:github.com/acme-org/app";

async function open(page: Page) {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await expect(page).toHaveURL(/session=/);
  const before = page.url();
  await page.getByTestId("settings-open").click();
  await expect(page.getByTestId("settings-page")).toBeVisible();
  return before;
}

const horizontalOverflow = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

test("Settings fills the window with no sidebar, and its back control returns where the user was", async ({ page }) => {
  const before = await open(page);
  await expect(page.getByTestId("sidebar")).toHaveCount(0);
  await expect(page.getByTestId("nav-toggle")).toHaveCount(0);
  const box = await page.getByTestId("settings-page").boundingBox();
  const viewport = page.viewportSize()!;
  expect(box!.width).toBeGreaterThanOrEqual(viewport.width - 1);
  await page.getByTestId("settings-back").click();
  await expect(page).toHaveURL(before);
  await expect(page.getByTestId("session-content")).toBeVisible();
});

test("the browser's Back leaves Settings in one step after index picks", async ({ page }) => {
  const before = await open(page);
  await page.getByTestId("settings-section-daemons").click();
  await page.getByTestId("settings-section-tokens").click();
  await expect(page).toHaveURL(/section=tokens/);
  await page.goBack();
  await expect(page).toHaveURL(before);
});

test("each section and group is a named region with a visible boundary", async ({ page }) => {
  await open(page);
  const names = { account: "Account", appearance: "Appearance", projects: "Projects", coordinators: "Coordinators", daemons: "Daemons", integrations: "Integrations", tokens: "Tokens" } as const;
  for (const id of SECTIONS) {
    const card = page.getByTestId(`settings-body-${id}`);
    await expect(card.getByRole("region", { name: names[id as keyof typeof names] }).first()).toBeVisible();
    const border = await card.evaluate((el) => parseFloat(getComputedStyle(el).borderTopWidth) > 0);
    expect(border).toBe(true);
  }
  const git = page.getByTestId(`project-group-git-${APP}`);
  await expect(git.getByRole("region", { name: "Git author — app" })).toBeVisible();
  await expect(git.getByRole("heading", { name: "Git author" })).toBeVisible();
  expect(await git.evaluate((el) => parseFloat(getComputedStyle(el).borderTopWidth) > 0)).toBe(true);
});

test("the index stays in place, marks the current section, and reaches a project's Git author in one pick", async ({ page }) => {
  await open(page);
  const index = page.getByTestId("settings-index");
  const top = (await index.boundingBox())!.y;
  await page.getByTestId("settings-section-projects").click();
  await expect(page.getByTestId("settings-section-projects")).toHaveAttribute("aria-current", "location");
  await expect(page.getByTestId(`project-group-git-${APP}`)).toBeVisible();
  await expect(page.getByTestId("settings-body-projects")).toBeInViewport();
  expect((await index.boundingBox())!.y).toBe(top);
  await page.getByTestId("settings-section-tokens").click();
  await expect(page.getByTestId("settings-section-tokens")).toHaveAttribute("aria-current", "location");
  await expect(page.getByTestId("settings-section-projects")).not.toHaveAttribute("aria-current", "location");
  await expect(index).toBeInViewport();
});

test("a section's address scrolls to its card", async ({ page }) => {
  await page.goto("/settings?section=integrations");
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("settings-body-integrations")).toBeInViewport();
  await expect(page.getByTestId("settings-section-integrations")).toHaveAttribute("aria-current", "location");
});

for (const width of [360, 1920]) {
  test(`no horizontal scroll at ${width} px, and the index is reachable`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await signIn(page);
    await page.getByTestId("settings-open").click();
    await expect(page.getByTestId("settings-page")).toBeVisible();
    await expect(page.getByTestId("settings-index")).toBeInViewport();
    await page.getByTestId("settings-section-projects").click();
    await expect(page.getByTestId(`orchestrator-project-${APP}`)).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    const page_ = (await page.getByTestId("settings-page").boundingBox())!;
    expect(page_.width).toBeGreaterThanOrEqual(width - 1);
  });
}

test("at 360 px the cards stack in one column", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 900 });
  await signIn(page);
  await page.getByTestId("settings-open").click();
  const a = (await page.getByTestId("settings-body-account").boundingBox())!;
  const b = (await page.getByTestId("settings-body-appearance").boundingBox())!;
  expect(Math.abs(a.x - b.x)).toBeLessThanOrEqual(1);
  expect(b.y).toBeGreaterThanOrEqual(a.y + a.height);
});

/** Where each group of a project is, and its card. */
async function projectGroups(page: Page) {
  const card = (await page.getByTestId("settings-body-projects").boundingBox())!;
  const groups = await page.locator(`[data-testid^="project-group-"][data-testid$="-${APP}"]`).evaluateAll((els) =>
    els.filter((el) => el.querySelector('[role="region"]')).map((el) => {
      const r = el.getBoundingClientRect();
      return { x: Math.round(r.x), y: r.y, right: r.right, bottom: r.bottom };
    }),
  );
  return { card, groups, columns: [...new Set(groups.map((g) => g.x))].sort((a, b) => a - b) };
}

for (const [width, columns] of [[1920, 3], [1280, 3], [900, 2], [599, 1]] as const) {
  test(`at ${width} px the cards fill the width and a project's groups stand in ${columns} column(s)`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await signIn(page);
    await page.getByTestId("settings-open").click();
    await page.getByTestId("settings-section-projects").click();
    await expect(page.getByTestId(`project-group-git-${APP}`)).toBeVisible();
    for (const id of ["projects", "daemons", "tokens"]) {
      const box = (await page.getByTestId(`settings-body-${id}`).boundingBox())!;
      expect(box.x).toBeLessThanOrEqual(21);
      expect(box.x + box.width).toBeGreaterThanOrEqual(width - 21 - 16); // A scroll bar takes its own room.
    }
    const { card, groups, columns: xs } = await projectGroups(page);
    expect(groups.length).toBe(10);
    expect(xs).toHaveLength(columns);
    // The columns reach the card's end, and none of them ends far above the tallest.
    expect(Math.max(...groups.map((g) => g.right))).toBeGreaterThanOrEqual(card.x + card.width - 17);
    const top = Math.min(...groups.map((g) => g.y));
    const heights = xs.map((x) => Math.max(...groups.filter((g) => g.x === x).map((g) => g.bottom)) - top);
    expect(Math.min(...heights) / Math.max(...heights)).toBeGreaterThan(0.5);
    // Each column starts at the top.
    for (const x of xs) expect(Math.min(...groups.filter((g) => g.x === x).map((g) => g.y)) - top).toBeLessThanOrEqual(1);
  });
}

test("short sections stand side by side in a wide window, as tall as each other", async ({ page }) => {
  await open(page);
  const a = (await page.getByTestId("settings-body-account").boundingBox())!;
  const b = (await page.getByTestId("settings-body-appearance").boundingBox())!;
  expect(Math.abs(a.y - b.y)).toBeLessThanOrEqual(1);
  expect(Math.abs(a.height - b.height)).toBeLessThanOrEqual(1);
  expect(b.x).toBeGreaterThan(a.x + a.width);
});

test("the index is a row of tabs under the header, and a pick of the second card in a row stays marked", async ({ page }) => {
  await open(page);
  const index = (await page.getByTestId("settings-index").boundingBox())!;
  const content = (await page.getByTestId("settings-content").boundingBox())!;
  expect(index.x).toBeLessThanOrEqual(1);
  expect(index.y + index.height).toBeLessThanOrEqual(content.y);
  expect(content.x).toBeLessThanOrEqual(1);
  await page.getByTestId("settings-section-tokens").click();
  await expect(page.getByTestId("settings-body-tokens")).toBeInViewport();
  await page.getByTestId("settings-section-appearance").click();
  await expect(page.getByTestId("settings-section-appearance")).toHaveAttribute("aria-current", "location");
  // Past the time a pick holds the mark by itself, a small scroll keeps it on the row's marked card.
  await page.waitForTimeout(1_100);
  await page.getByTestId("settings-content").evaluate((el) => el.scrollTo({ top: 4 }));
  await page.waitForTimeout(200);
  await expect(page.getByTestId("settings-section-appearance")).toHaveAttribute("aria-current", "location");
});

test("unsaved edits survive a change of the number of columns", async ({ page }) => {
  await open(page);
  await page.getByTestId("settings-section-projects").click();
  const url = page.getByLabel("Repository URL of app");
  await url.fill("https://example.com/unsaved.git");
  for (const width of [900, 500, 1280]) {
    await page.setViewportSize({ width, height: 900 });
    await expect(url).toHaveValue("https://example.com/unsaved.git");
  }
});

test("Tab runs back control, index, then the cards in visual order", async ({ page, browserName }) => {
  // WebKit's Tab skips links and buttons unless the system setting says otherwise.
  test.skip(browserName === "webkit", "WebKit tabs to form fields only by default");
  await open(page);
  // The mock's signed-in user is an owner, so the index also lists Users (#1953).
  await expect(page.getByTestId("settings-section-users")).toBeVisible();
  const entries = [...SECTIONS, "users"];
  await page.getByTestId("settings-back").focus();
  const order: string[] = [];
  for (let i = 0; i < entries.length; i += 1) {
    await page.keyboard.press("Tab");
    order.push((await page.evaluate(() => document.activeElement?.getAttribute("data-testid"))) ?? "");
  }
  expect(order).toEqual(entries.map((id) => `settings-section-${id}`));
  // Next: the first control in the first card (Account's Sign out), before any later card's.
  await page.keyboard.press("Tab");
  // Firefox makes a scrollable container a tab stop of its own: step past the page scroller.
  const onScroller = await page.evaluate(() => {
    const el = document.activeElement as HTMLElement | null;
    return !!el && !el.closest('[data-testid^="settings-body-"]') && el.scrollHeight > el.clientHeight;
  });
  if (browserName === "firefox" && onScroller) await page.keyboard.press("Tab");
  const inAccount = await page.evaluate(() => !!document.activeElement?.closest('[data-testid="settings-body-account"]'));
  expect(inAccount).toBe(true);
});

for (const scheme of ["light", "dark"] as const) {
  test(`axe finds no contrast, name or ARIA fault in Settings, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await open(page);
    const result = await new AxeBuilder({ page })
      .include('[data-testid="settings-page"]')
      .withRules(["color-contrast", "button-name", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value", "aria-valid-attr", "landmark-unique"])
      .analyze();
    expect(result.violations.map((v) => `${v.id}: ${v.nodes.length}`)).toEqual([]);
  });
}
