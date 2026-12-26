// 2174 T017 (US3; FR-009, FR-010, SC-004, SC-005): every dialog closes on Escape in three browsers, and
// New session from a selected worktree starts the daemon's default kind there with Start alone.
import { expect, test, type Page } from "@playwright/test";
import { signIn, startNewSession } from "./helpers";

// A session in a worktree that is not the project's default one, so Rename is offered.
const openSession = async (page: Page) => {
  // feature-2 is closed in the tree (2174 FR-018): open it, then its first session is the third.
  // The name, not the row's middle: a worktree with parallel runs has its count badge in the row (#1956).
  await page.getByRole("treeitem", { name: /^feature-2, branch/ }).first().getByTestId("location-name").click();
  await page.keyboard.press("ArrowRight");
  await page.getByTestId("session-row").nth(2).click();
  await expect(page.getByTestId("session-title")).toBeVisible();
};

/** A project row's Setup and Forget are in its overflow menu (2174 FR-023). */
async function projectAction(page: Page, id: string): Promise<void> {
  await page.getByTestId("project-actions").first().click();
  await page.getByTestId(id).click();
}

const dialogs: { name: string; testID: string; open(page: Page): Promise<void> }[] = [
  { name: "New session", testID: "new-session-dialog", open: (page) => page.getByRole("button", { name: "New session", exact: true }).first().click() },
  { name: "Add project", testID: "add-project-dialog", open: (page) => page.getByTestId("add-project-action").click() },
  { name: "New worktree", testID: "new-worktree-dialog", open: (page) => page.getByTestId("new-worktree-action").first().click() },
  { name: "Setup", testID: "project-setup-dialog", open: (page) => projectAction(page, "project-setup-action") },
  { name: "Forget project", testID: "forget-project-dialog", open: (page) => projectAction(page, "forget-project-action") },
  {
    name: "Rename",
    testID: "rename-session-dialog",
    open: async (page) => {
      await openSession(page);
      await page.getByTestId("session-menu").click();
      await page.getByTestId("rename-session-action").click();
    },
  },
  {
    name: "End session",
    testID: "end-session-dialog",
    open: async (page) => {
      await openSession(page);
      await page.getByTestId("session-menu").click();
      await page.getByTestId("end-session-action").click();
    },
  },
];

for (const d of dialogs) {
  test(`Escape closes the ${d.name} dialog`, async ({ page }) => {
    await signIn(page);
    await d.open(page);
    await expect(page.getByTestId(d.testID)).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByTestId(d.testID)).toHaveCount(0);
  });
}

test("Escape closes the quick switcher from its field, and only the topmost overlay", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("quick-switcher-open").click();
  await expect(page.getByTestId("quick-switcher-field")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("quick-switcher")).toHaveCount(0);
  await expect(page.getByTestId("sidebar")).toBeVisible();
});

test("New session from a selected worktree starts the default kind there with Start alone", async ({ page }) => {
  await signIn(page);
  const row = page.getByTestId("location-row").nth(2);
  const worktree = (await row.getByTestId("location-name").textContent()) ?? "";
  await row.click();
  await page.getByTestId("new-session-fab").click();
  await startNewSession(page);
  // The mock names a session after its kind: an agent of the default kind started, not a terminal.
  await expect(page.getByTestId("session-title")).toHaveText(/^claude_code \d+$/);
  await expect(page.getByTestId("breadcrumb")).toContainText(worktree);
});

// 2174 FR-011 (US3 scenario 3), closing the e2e gap the close-out found: the location search narrows the list.
test("the New session location search narrows the locations and says when none match", async ({ page }) => {
  await signIn(page);
  await page.getByRole("button", { name: "New session", exact: true }).first().click();
  const dialog = page.getByTestId("new-session-dialog");
  const options = dialog.getByRole("radio");
  const all = await options.count();
  expect(all).toBeGreaterThan(1);
  const search = dialog.getByTestId("new-session-location-search");
  await search.fill("feature-2");
  // The checked location stays listed (2310: in Recent or its group) even when it does not match, so the list holds it plus the matches.
  await expect(options.filter({ hasText: "feature-2" }).first()).toBeVisible();
  expect(await options.count()).toBeLessThan(all);
  await search.fill("zzz-no-such-location");
  await expect(dialog.getByText("No location matches.")).toBeVisible();
  await search.fill("");
  await expect(options).toHaveCount(all);
});

// 2381 T067 (R-DIALOG-1, R-MENU-1): every dialog is one surface, and a menu is another; its confirm button is last.
for (const d of dialogs) {
  test(`the ${d.name} dialog has the kit's surface, title and action row`, async ({ page }) => {
    await signIn(page);
    await d.open(page);
    const surface = page.getByTestId(`${d.testID}-surface`);
    await expect(surface).toHaveCSS("border-radius", "16px");
    await expect(surface).toHaveCSS("border-top-width", "1px");
    const title = surface.getByRole("heading").first();
    await expect(title).toHaveCSS("font-size", "20px");
    // The title, the content and the last button share the surface's 20 px padding.
    const box = (await surface.boundingBox())!;
    const heading = (await title.boundingBox())!;
    const last = (await surface.getByRole("button").last().boundingBox())!;
    expect(Math.round(heading.x - box.x)).toBe(21);
    expect(Math.round(box.x + box.width - (last.x + last.width))).toBe(21);
    expect(Math.round(box.y + box.height - (last.y + last.height))).toBe(21);
  });
}

test("a menu's items are 40 px tall on a rounded surface, and picking none changes nothing", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("project-actions").first().click();
  const item = page.getByTestId("forget-project-action");
  await expect(item).toBeVisible();
  await expect.poll(async () => Math.round((await item.boundingBox())!.height)).toBe(40);
  await expect(page.getByTestId("app-menu-surface")).toHaveCSS("border-radius", "10px");
  await page.keyboard.press("Escape");
  await expect(item).toHaveCount(0);
  await expect(page.getByTestId("forget-project-dialog")).toHaveCount(0);
});
