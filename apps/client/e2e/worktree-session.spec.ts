// 2198 M1 (US1, FR-001-FR-004, SC-001): the worktree to session flow against the mock. A session started
// in a new worktree shows selected under that worktree, expanded, beside a default row that reads
// "default worktree"; a manual collapse survives the `?session=` push; a worktree picked in the phone's
// modal drawer is where New session opens; a `?session=` id the first snapshot lacks is kept.
import { expect, test, type Page } from "@playwright/test";
import { pushChange, signIn } from "./helpers";

const tree = (page: Page) => page.getByTestId("sidebar-tree");
const worktree = (page: Page, name: string) => tree(page).getByRole("treeitem", { name: new RegExp(`^${name}, branch`) });

/** Creates `branch` in the first project through its New worktree dialog, then starts a terminal session there. */
async function newWorktreeSession(page: Page, branch: string, scope = page.locator("body")): Promise<void> {
  await scope.getByTestId("new-worktree-action").first().click();
  await page.getByTestId("worktree-branch-name").fill(branch);
  await page.getByRole("button", { name: "Create" }).click();
  await expect(page.getByTestId("new-session-dialog")).toBeVisible();
  await page.getByTestId("new-session-start").click();
  await expect(page.getByTestId("session-header")).toBeVisible();
}

test("a session started in a new worktree shows selected under it, expanded, beside a default worktree row", async ({ page }) => {
  await signIn(page);
  await newWorktreeSession(page, "feat-x");
  const created = worktree(page, "feat-x");
  await expect(created).toHaveAttribute("aria-expanded", "true");
  await expect(tree(page).locator('[data-testid="session-row"][aria-current="page"]')).toHaveCount(1);
  await expect(created.locator("xpath=following-sibling::*[1]")).toHaveAttribute("aria-current", "page");
  await expect(tree(page).getByTestId("location-name").filter({ hasText: "default worktree" }).first()).toBeVisible();
  // Other worktrees keep their state: a second one stays collapsed.
  await expect(worktree(page, "feature-2").first()).toHaveAttribute("aria-expanded", "false");
});

test("a manual collapse is kept across the ?session= push, and the open session's worktree stays collapsed until the session changes", async ({ page }) => {
  await signIn(page);
  await newWorktreeSession(page, "feat-y");
  // The second project's default worktree is open by default; the user closes it, and the push of another session keeps it closed.
  const other = tree(page).getByRole("treeitem", { name: "default worktree, branch main" }).nth(1);
  await other.getByTestId("location-name").click();
  await page.keyboard.press("ArrowLeft");
  await expect(other).toHaveAttribute("aria-expanded", "false");
  // The open session's own worktree, closed by hand, stays closed while that session is open.
  await worktree(page, "feat-y").getByTestId("location-name").click();
  await page.keyboard.press("ArrowLeft");
  await expect(worktree(page, "feat-y")).toHaveAttribute("aria-expanded", "false");
  await tree(page).getByTestId("session-row").first().click();
  await expect(page).toHaveURL(/\?session=/);
  await expect(tree(page).getByRole("treeitem", { name: "default worktree, branch main" }).nth(1)).toHaveAttribute("aria-expanded", "false");
  await expect(worktree(page, "feat-y")).toHaveAttribute("aria-expanded", "false");
});

test("a session that ended while its entry was behind is replaced on Back, not left in the address", async ({ page }) => {
  await signIn(page);
  await tree(page).getByTestId("session-row").first().click();
  // The click returns before the URL carries `?session=`: read the id only once it does (a null id made the
  // removal below a no-op, so the session never ended and Back kept it; seen 3 in 50 runs on two cores).
  await expect(page).toHaveURL(/\?session=/);
  const id = new URL(page.url()).searchParams.get("session")!;
  expect(id).toBeTruthy();
  await page.getByTestId("overview-destination").click();
  await expect(page.getByTestId("overview-card").first()).toBeVisible();
  await pushChange(page, { kind: "remove", entity: { type: "session", id } });
  await page.goBack();
  await expect.poll(() => new URL(page.url()).searchParams.get("session")).toBeNull();
});

test("a worktree picked in the modal drawer is where New session opens", async ({ page }) => {
  await page.setViewportSize({ width: 400, height: 800 });
  await signIn(page);
  await page.getByTestId("nav-toggle").click();
  await page.getByTestId("modal-drawer").getByRole("treeitem", { name: /^feature-2, branch/ }).first().getByTestId("location-name").click();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
  await page.getByTestId("new-session-fab").click();
  await expect(page.getByTestId("new-session-dialog")).toBeVisible();
  // The selected worktree is the Recent row, preselected (2310 FR-006).
  await expect(page.getByTestId("new-session-picker").getByRole("radio", { name: /^feature-2, project project-11, branch/, checked: true })).toHaveCount(1);
});

test("a ?session= id the first snapshot lacks is kept, then selected once listed", async ({ page }) => {
  await page.goto("/?session=d1-p1-l3-s9");
  await page.getByRole("button", { name: /GitHub/ }).click();
  await expect(page.getByTestId("overview-pane")).toBeVisible();
  expect(new URL(page.url()).searchParams.get("session")).toBe("d1-p1-l3-s9");
  await pushChange(page, { kind: "upsert", entity: { type: "session", value: { id: "d1-p1-l3-s9", locationId: "d1-p1-l3", name: "late session", kind: "terminal", state: "working" } } });
  await expect(page.getByTestId("session-header")).toBeVisible();
  await expect(tree(page).locator('[data-testid="session-row"][aria-current="page"]')).toHaveCount(1);
});
