// 2174 T109 (US7, FR-026, FR-042, SC-008, SC-011): the drawer resizes between 240 and 480 px by drag
// or keys and collapses to the navigation rail; both survive a reload; Tab runs bar, rail (FAB first),
// content; axe passes on the rail and the resize handle in light and dark.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { signIn, startNewSession, openFromOverview } from "./helpers";

/** Reloads the page; the mock's session is in memory only, so it signs in again. */
async function reload(page: Page) {
  await page.reload();
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("overview-pane")).toBeVisible();
}

const width = async (page: Page) => Math.round((await page.getByTestId("drawer").boundingBox())!.width);

/** Drags the drawer's edge by `dx` px with the mouse. */
async function drag(page: Page, dx: number) {
  const box = (await page.getByTestId("drawer-resize").boundingBox())!;
  const x = box.x + box.width / 2;
  const y = box.y + box.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  for (let i = 1; i <= 5; i += 1) await page.mouse.move(x + (dx * i) / 5, y);
  await page.mouse.up();
}

test("dragging the edge resizes the drawer, clamped to 240–480 px, and the width survives a reload", async ({ page }) => {
  await signIn(page);
  expect(await width(page)).toBe(300);
  await drag(page, 100);
  expect(await width(page)).toBe(400);
  await drag(page, 400);
  expect(await width(page)).toBe(480);
  await drag(page, -600);
  expect(await width(page)).toBe(240);
  await drag(page, 160);
  await reload(page);
  await expect(page.getByTestId("drawer")).toBeVisible();
  expect(await width(page)).toBe(400);
});

test("the resize handle steps by 16 px with Left and Right, and Home and End go to the bounds", async ({ page }) => {
  await signIn(page);
  const handle = page.getByTestId("drawer-resize");
  await handle.focus();
  await expect(handle).toHaveAttribute("aria-valuenow", "300");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  expect(await width(page)).toBe(332);
  await page.keyboard.press("ArrowLeft");
  await expect(handle).toHaveAttribute("aria-valuenow", "316");
  await page.keyboard.press("End");
  expect(await width(page)).toBe(480);
  await page.keyboard.press("Home");
  expect(await width(page)).toBe(240);
});

test("the navigation icon collapses the drawer to the rail and back; the rail survives a reload", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signIn(page);
  await page.getByTestId("drawer-resize").focus();
  await page.keyboard.press("End");
  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("drawer")).toHaveCount(0);
  const rail = page.getByTestId("rail");
  await expect(rail).toBeVisible();
  expect((await rail.boundingBox())!.width).toBeLessThanOrEqual(80);
  // The rail: icon-only FAB, the Overview destination, the expand control; no filter, tree or Add project.
  await expect(rail.getByTestId("new-session-fab")).toBeVisible();
  await expect(rail.getByTestId("new-session-fab")).not.toContainText("New session");
  await expect(rail.getByTestId("rail-destination-overview")).toHaveAttribute("aria-current", "page");
  await expect(page.getByTestId("sidebar-filter")).toHaveCount(0);
  await expect(page.getByTestId("sidebar-tree")).toHaveCount(0);
  const order = await rail.evaluate((el) =>
    Array.from(el.querySelectorAll('[data-testid="new-session-fab"], [data-testid="rail-destination-overview"], [data-testid="rail-expand"]')).map((n) => n.getAttribute("data-testid")),
  );
  expect(order).toEqual(["new-session-fab", "rail-destination-overview", "rail-expand"]);
  // The main pane takes the freed space.
  expect((await page.getByTestId("content-pane").boundingBox())!.width).toBeGreaterThanOrEqual(1340);
  await reload(page);
  await expect(page.getByTestId("rail")).toBeVisible();
  await page.getByTestId("rail-expand").click();
  await expect(page.getByTestId("rail")).toHaveCount(0);
  expect(await width(page)).toBe(480);
  await page.getByTestId("nav-toggle").click();
  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("drawer")).toBeVisible();
});

test("the rail's FAB opens New session and its Overview destination shows the Overview", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await expect(page.getByTestId("session-title")).toBeVisible();
  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("rail-destination-overview")).not.toHaveAttribute("aria-current", "page");
  await page.getByTestId("rail-destination-overview").click();
  await expect(page.getByTestId("session-title")).toHaveCount(0);
  await page.getByTestId("rail").getByTestId("new-session-fab").click();
  await expect(page.getByTestId("new-session-dialog")).toBeVisible();
});

// The status mark (3069 FR-207) sits at the rail's foot, above its expand control.
test("Tab runs top app bar, rail (FAB first), then content", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("rail")).toBeVisible();
  await page.getByTestId("account-menu").focus();
  const seen: string[] = [];
  for (let i = 0; i < 6; i += 1) {
    await page.keyboard.press("Tab");
    seen.push(
      await page.evaluate(() => {
        const el = document.activeElement;
        if (el?.closest('[data-testid="rail"]')) return `rail:${el.closest("[data-testid]")?.getAttribute("data-testid")}`;
        return el?.closest('[data-testid="content-pane"]') ? "content" : "other";
      }),
    );
  }
  expect(seen).toEqual(["rail:new-session-fab", "rail:rail-destination-coordinators", "rail:rail-destination-overview", "rail:desk-status-mark", "rail:rail-expand", "content"]);
});

for (const scheme of ["light", "dark"] as const) {
  test(`axe ARIA, names and contrast pass on the resize handle and the rail, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page);
    const rules = ["color-contrast", "button-name", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value", "aria-valid-attr", "aria-allowed-role"];
    const handle = await new AxeBuilder({ page }).include('[data-testid="drawer-resize"]').withRules(rules).analyze();
    expect(handle.violations).toEqual([]);
    await page.getByTestId("nav-toggle").click();
    const rail = await new AxeBuilder({ page }).include('[data-testid="rail"]').withRules(rules).analyze();
    expect(rail.violations).toEqual([]);
  });
}

// Review A M4b F1: the tree's selection goes with the drawer, so New session from the rail opens on
// the open session's worktree (FR-010), not on a worktree selected out of sight.
test("New session from the rail starts on the open session's worktree, not one selected in the hidden tree", async ({ page }) => {
  await signIn(page);
  await openFromOverview(page, "default worktree");
  // Selected after the session opened: a new history entry would start the page afresh.
  const picked = page.getByTestId("location-row").filter({ hasText: "feature-5" }).first();
  await picked.click();
  await expect(page.getByRole("treeitem", { selected: true })).toHaveAttribute("aria-label", /^feature-5, /);
  await expect(page.getByTestId("breadcrumb-worktree")).toHaveText("default worktree");
  const project = (await page.getByTestId("breadcrumb-project").textContent()) ?? "";
  await page.getByTestId("nav-toggle").click();
  await page.getByTestId("rail").getByTestId("new-session-fab").click();
  await startNewSession(page);
  await expect(page.getByTestId("session-title")).toHaveText(/^claude_code \d+$/);
  await expect(page.getByTestId("breadcrumb-project")).toHaveText(project);
  await expect(page.getByTestId("breadcrumb-worktree")).toHaveText("default worktree");
});

// Review A M4b r3 F1: narrowing the window below 600 px hides the tree, and its selection with it.
test("a worktree selected in the wide drawer is not used once the window narrows", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("location-row").filter({ hasText: "feature-5" }).first().click();
  await expect(page.getByRole("treeitem", { selected: true })).toHaveAttribute("aria-label", /^feature-5, /);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByTestId("new-session-fab").click();
  await startNewSession(page);
  await expect(page.getByTestId("session-title")).toHaveText(/^claude_code \d+$/);
  // A phone's bar has no path (3069 FR-012): read it wide again.
  await page.setViewportSize({ width: 1280, height: 844 });
  await expect(page.getByTestId("breadcrumb-worktree")).toHaveText("default worktree");
});

// #3289: the rail has no room to spare, so a wider tile or font is easy to lose.
test("every destination label of the collapsed rail is shown whole", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signIn(page);
  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("rail")).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  for (const label of ["Coordinators", "Overview"]) {
    const text = page.getByTestId("rail").getByText(label, { exact: true });
    await expect(text).toBeVisible();
    expect(await text.evaluate((el) => el.scrollWidth - el.clientWidth), label).toBeLessThanOrEqual(0);
  }
});
