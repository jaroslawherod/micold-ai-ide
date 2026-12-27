// 2174 T100 (US6, FR-018-FR-024, SC-003): the sidebar tree against the mock. One Tab enters it and one
// more leaves it; the tree keys move the focus; the filter keeps matches and their ancestors; worktrees
// nest under their mock parents; project names stay readable; axe passes on the tree in both themes.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { signIn, openFromOverview, pushChange } from "./helpers";

const focused = (page: Page) => page.evaluate(() => ({ testId: document.activeElement?.getAttribute("data-testid"), label: document.activeElement?.getAttribute("aria-label"), role: document.activeElement?.getAttribute("role") }));

test("one Tab enters the tree and one more leaves it; arrows, Home, End and Enter work", async ({ page }) => {
  await signIn(page);
  const tree = page.getByTestId("sidebar-tree");
  await expect(tree.getByRole("treeitem").first()).toBeVisible();
  // From the filter box, the attention list's buttons (if any) come next, then the tree.
  await page.getByTestId("sidebar-filter").focus();
  let steps = 0;
  while ((await focused(page)).role !== "treeitem" && steps < 40) {
    await page.keyboard.press("Tab");
    steps += 1;
  }
  expect((await focused(page)).label).toBe("workstation, Online");
  await page.keyboard.press("Tab");
  // Out of the tree altogether: its rows' buttons are not tab stops (review A r1 F1).
  expect(await page.evaluate(() => !!document.activeElement?.closest('[data-testid="sidebar-tree"]'))).toBe(false);
  await page.keyboard.press("Shift+Tab");
  expect((await focused(page)).label).toBe("workstation, Online");
  await page.keyboard.press("ArrowDown");
  expect((await focused(page)).label).toBe("project-11");
  await page.keyboard.press("ArrowLeft");
  await expect(tree.getByRole("treeitem", { name: "project-11" })).toHaveAttribute("aria-expanded", "false");
  await page.keyboard.press("ArrowRight");
  await expect(tree.getByRole("treeitem", { name: "project-11" })).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press("ArrowRight");
  expect((await focused(page)).label).toBe("default worktree, branch main");
  // main is open (a `default` row): Left closes it, a second Left goes to its parent.
  await page.keyboard.press("ArrowLeft");
  await expect(tree.getByRole("treeitem", { name: "default worktree, branch main" }).first()).toHaveAttribute("aria-expanded", "false");
  await page.keyboard.press("ArrowLeft");
  expect((await focused(page)).label).toBe("project-11");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("End");
  await page.keyboard.press("Home");
  expect((await focused(page)).label).toBe("workstation, Online");
  // Enter opens or closes a project once (review A r1 F2: keydown and the press both toggled).
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(tree.getByRole("treeitem", { name: "project-11" })).toHaveAttribute("aria-expanded", "false");
  await page.keyboard.press("Enter");
  await expect(tree.getByRole("treeitem", { name: "project-11" })).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press("Home");
  // Down to main's first session, then Enter opens it.
  for (let i = 0; i < 3; i += 1) await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(page.getByTestId("breadcrumb")).toBeVisible();
});

test("worktrees nest under their mock parents, the unlisted parent's under main", async ({ page }) => {
  await signIn(page);
  const row = (name: string) => page.getByTestId("sidebar-tree").getByRole("treeitem", { name: new RegExp(`^${name}, branch`) }).first();
  await expect(row("default worktree")).toHaveAttribute("aria-level", "3");
  await expect(row("feature-2")).toHaveAttribute("aria-level", "4");
  await expect(row("feature-5")).toHaveAttribute("aria-level", "4");
  // The chevron opens a row for the pointer (review A r1 F3).
  await row("feature-2").getByTestId("tree-toggle").click();
  // The click leaves the keyboard on the row (review A r2 F1).
  await expect(row("feature-2")).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press("ArrowDown");
  expect((await focused(page)).label).toMatch(/^session \d+, /);
  await expect(row("feature-3")).toHaveAttribute("aria-level", "5");
  await expect(row("feature-4")).toHaveAttribute("aria-level", "5");
});

test("the filter shows matches with their ancestors, says No matches, and clearing restores the tree", async ({ page }) => {
  await signIn(page);
  const rows = page.getByTestId("sidebar-tree").getByRole("treeitem");
  const before = await rows.count();
  await page.getByTestId("sidebar-filter").fill("feature-4");
  await expect(page.getByTestId("sidebar-tree").getByRole("treeitem", { name: /^feature-4, branch/ })).toHaveCount(6);
  await expect(page.getByTestId("sidebar-tree").getByRole("treeitem", { name: /^feature-2, branch/ })).toHaveCount(6);
  await expect(page.getByTestId("sidebar-tree").getByRole("treeitem", { name: /^feature-5, branch/ })).toHaveCount(0);
  await page.getByTestId("sidebar-filter").fill("zzz no row");
  await expect(page.getByText("No matches")).toBeVisible();
  await page.getByRole("button", { name: "Clear the filter" }).click();
  await expect(rows).toHaveCount(before);
});

test("the filter finds the default worktree by its label and by its own name (2198 FR-001)", async ({ page }) => {
  await signIn(page);
  const defaults = page.getByTestId("sidebar-tree").getByRole("treeitem", { name: "default worktree, branch main" });
  await page.getByTestId("sidebar-filter").fill("default wor");
  await expect(defaults.first()).toBeVisible();
  await page.getByTestId("sidebar-filter").fill("main");
  await expect(defaults.first()).toBeVisible();
});

for (const width of [240, 480]) {
  test(`a long project name is readable in full at a ${width} px drawer`, async ({ page }) => {
    await signIn(page);
    await page.getByTestId("drawer").evaluate((el, w) => ((el as HTMLElement).style.width = `${w}px`), width);
    const header = page.getByTestId("project-header").first();
    const clipped = await header.evaluate((el) => el.scrollWidth > el.clientWidth + 1 || getComputedStyle(el).textOverflow === "ellipsis");
    expect(clipped).toBe(false);
  });
}

for (const scheme of ["light", "dark"] as const) {
  test(`axe ARIA, button names and contrast pass on the tree, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await signIn(page);
    await expect(page.getByTestId("sidebar-tree")).toBeVisible();
    const results = await new AxeBuilder({ page }).include('[data-testid="sidebar-tree"]').withRules(["aria-allowed-attr", "aria-required-children", "aria-required-parent", "aria-valid-attr-value", "button-name", "color-contrast"]).analyze();
    expect(results.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
    // Rows and their icon buttons show a focus indicator.
    await page.getByTestId("sidebar-tree").getByRole("treeitem").first().focus();
    const outline = await page.evaluate(() => getComputedStyle(document.activeElement!).outlineStyle);
    expect(outline).toBe("solid");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Shift+F10");
    expect(await page.evaluate(() => document.activeElement?.getAttribute("data-testid"))).toBe("new-worktree-action");
    // Paper draws the ring on the icon button's container, around the focused pressable.
    const ringed = await page.evaluate(() => {
      for (let el: Element | null = document.activeElement; el && el !== document.body; el = el.parentElement) if (getComputedStyle(el).outlineStyle === "solid") return true;
      return false;
    });
    expect(ringed).toBe(true);
    await page.keyboard.press("Escape");
    expect((await focused(page)).label).toBe("project-11");
  });
}

// M4b (M4a's open question): opening a session in a worktree nested under a closed one opens the rows
// above it, so its row shows without expanding anything; a row closed afterwards stays closed.
test("the open session's worktree and its ancestors open by themselves", async ({ page }) => {
  await signIn(page);
  const tree = page.getByTestId("sidebar-tree");
  const row = (name: RegExp) => tree.getByRole("treeitem", { name }).first();
  // feature-3 sits under feature-2, closed by default: its sessions are not shown.
  await expect(row(/^feature-2, branch/)).toHaveAttribute("aria-expanded", "false");
  await expect(tree.getByRole("treeitem", { name: /^session 5, / })).toHaveCount(0);
  await openFromOverview(page, "feature-3", "session 5");
  await expect(page.getByTestId("session-title")).toBeVisible();
  await expect(row(/^feature-2, branch/)).toHaveAttribute("aria-expanded", "true");
  await expect(row(/^feature-3, branch/)).toHaveAttribute("aria-expanded", "true");
  const session = tree.getByRole("treeitem", { name: /^session 5, / });
  await expect(session).toBeVisible();
  await expect(session).toHaveAttribute("aria-current", /.+/);
  // Closing its worktree by hand sticks while the session stays open.
  await row(/^feature-3, branch/).getByTestId("tree-toggle").click();
  await expect(row(/^feature-3, branch/)).toHaveAttribute("aria-expanded", "false");
  await expect(tree.getByRole("treeitem", { name: /^session 5, / })).toHaveCount(0);
});

// M4a review B follow-up: the drawer's header (FAB, Overview, filter) and Add project stay in view
// while the tree scrolls.
test("the FAB, the filter and Add project stay in view while the tree scrolls", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 600 });
  await signIn(page);
  const body = page.getByTestId("drawer-body");
  const before = (await page.getByTestId("sidebar-filter").boundingBox())!;
  await body.evaluate((el) => {
    const scroller = el.scrollHeight > el.clientHeight ? el : (el.querySelector("div") as HTMLElement);
    scroller.scrollTop = scroller.scrollHeight;
  });
  await expect.poll(() => body.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
  await expect(page.getByTestId("sidebar-filter")).toBeInViewport();
  await expect(page.getByTestId("drawer").getByTestId("new-session-fab")).toBeInViewport();
  await expect(page.getByTestId("add-project-action")).toBeInViewport();
  expect((await page.getByTestId("sidebar-filter").boundingBox())!.y).toBe(before.y);
});


// 3069 US8, FR-208, SC-203: a long waiting list does not push the tree out of sight.
test("with 32 and more waiting sessions the sidebar lists 3, and the tree's first row is in view", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await signIn(page);
  for (let i = 0; i < 32; i += 1) await pushChange(page, { kind: "upsert", entity: { type: "session", value: { id: `waits-${i}`, locationId: "d1-p1-l1", name: `waits ${i}`, kind: "structured", state: "waiting" } } });
  const rows = page.getByTestId("attention-row");
  await expect(rows).toHaveCount(3);
  const total = Number(await page.getByTestId("attention-count").innerText());
  expect(total).toBeGreaterThanOrEqual(32);
  await expect(page.getByTestId("sidebar-tree").getByRole("treeitem").first()).toBeInViewport({ ratio: 1 });
  const more = page.getByTestId("attention-more");
  await expect(more).toHaveText(`Show ${total - 3} more`);
  await more.click();
  await expect(rows).toHaveCount(total);
  await more.click();
  await expect(rows).toHaveCount(3);
});
