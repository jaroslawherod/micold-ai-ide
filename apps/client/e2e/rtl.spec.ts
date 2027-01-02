// 2232 T024 (US4 scenario 3, FR-008): under `dir=rtl`, set before the page loads, the layout mirrors:
// the drawer and rail sit on the right, the drawer's resize handle on its left (start-side-away) edge
// and its arrow keys swap, the breadcrumb runs right to left, the rail's expand icon flips, and the
// phone's modal drawer opens on the right.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { createCoordinator, openSeeded, seedChildren, openDecision, seedBoard, signIn, signInToDesk } from "./helpers";

// The init script runs before the page's own document element exists in some browsers: set `dir` the
// moment one does, ahead of the first render.
const rtl = (page: Page) =>
  page.addInitScript(() => {
    const set = () => document.documentElement?.setAttribute("dir", "rtl");
    set();
    if (document.documentElement?.getAttribute("dir") !== "rtl") new MutationObserver((_, o) => document.documentElement && (set(), o.disconnect())).observe(document, { childList: true });
  });
const box = async (page: Page, id: string) => (await page.getByTestId(id).first().boundingBox())!;
const centre = (b: { x: number; width: number }) => b.x + b.width / 2;

test("the drawer and its resize handle sit on the right, the content on the left", async ({ page }) => {
  await rtl(page);
  await signIn(page);
  const viewport = page.viewportSize()!;
  const drawer = await box(page, "drawer");
  const content = await box(page, "content-pane");
  expect(centre(drawer)).toBeGreaterThan(viewport.width / 2);
  expect(drawer.x + drawer.width).toBeGreaterThan(viewport.width - 2);
  expect(content.x + content.width).toBeLessThanOrEqual(drawer.x + 1);
  // The handle is on the drawer's content-facing (left) edge.
  const handle = await box(page, "drawer-resize");
  expect(Math.abs(centre(handle) - drawer.x)).toBeLessThanOrEqual(handle.width);
});

test("the resize handle's arrow keys mirror: Left widens, Right narrows", async ({ page }) => {
  await rtl(page);
  await signIn(page);
  const handle = page.getByTestId("drawer-resize");
  const before = Number(await handle.getAttribute("aria-valuenow"));
  await handle.focus();
  await page.keyboard.press("ArrowLeft");
  await expect(handle).toHaveAttribute("aria-valuenow", String(before + 16));
  await page.keyboard.press("ArrowRight");
  await expect(handle).toHaveAttribute("aria-valuenow", String(before));
});

test("dragging the handle left widens the drawer", async ({ page }) => {
  await rtl(page);
  await signIn(page);
  const handle = await box(page, "drawer-resize");
  const before = (await box(page, "drawer")).width;
  await page.mouse.move(centre(handle), handle.y + 100);
  await page.mouse.down();
  await page.mouse.move(centre(handle) - 40, handle.y + 100, { steps: 4 });
  await page.mouse.up();
  expect((await box(page, "drawer")).width).toBeGreaterThan(before + 20);
});

test("the collapsed rail is on the right and its expand icon points the other way", async ({ page, context }) => {
  await rtl(page);
  await signIn(page);
  await page.getByTestId("nav-toggle").click();
  const viewport = page.viewportSize()!;
  const rail = await box(page, "rail");
  expect(centre(rail)).toBeGreaterThan(viewport.width / 2);
  const fab = await box(page, "new-session-fab");
  expect(fab.x).toBeGreaterThanOrEqual(rail.x - 1);
  expect(fab.x + fab.width).toBeLessThanOrEqual(rail.x + rail.width + 1);
  const glyph = (p: Page) => p.getByTestId("rail-expand").evaluate((el) => el.textContent ?? "");
  const mirrored = await glyph(page);
  const ltr = await context.newPage();
  // The collapsed drawer is a saved preference, shared through the context: it starts collapsed too.
  await signIn(ltr);
  const plain = await glyph(ltr);
  expect(mirrored).not.toBe("");
  expect(mirrored).not.toBe(plain);
});

test("the breadcrumb reads right to left: project, worktree, then the session title to its left", async ({ page }) => {
  await rtl(page);
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const project = await box(page, "breadcrumb-project");
  const title = await box(page, "session-title");
  expect(centre(project)).toBeGreaterThan(centre(title));
  const back = page.getByTestId("session-back");
  await expect(back).toBeVisible();
  expect(centre(await box(page, "session-back"))).toBeGreaterThan(centre(project));
});

test("a tree row opens with Left and closes with Right", async ({ page }) => {
  await rtl(page);
  await signIn(page);
  const rows = page.getByTestId("drawer").getByRole("treeitem");
  const first = rows.first();
  await first.focus();
  const expanded = (await first.getAttribute("aria-expanded")) === "true";
  // Both directions, whichever state the row starts in: Left opens, Right closes.
  await page.keyboard.press(expanded ? "ArrowRight" : "ArrowLeft");
  await expect(first).toHaveAttribute("aria-expanded", expanded ? "false" : "true");
  await page.keyboard.press(expanded ? "ArrowLeft" : "ArrowRight");
  await expect(first).toHaveAttribute("aria-expanded", expanded ? "true" : "false");
});

test("a direction set after the app has rendered mirrors the rail's expand chevron without a re-render", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("nav-toggle").click();
  const glyph = () => page.getByTestId("rail-expand").evaluate((el) => el.textContent ?? "");
  const plain = await glyph();
  await page.evaluate(() => document.documentElement.setAttribute("dir", "rtl"));
  await expect.poll(glyph).not.toBe(plain);
  await page.evaluate(() => document.documentElement.setAttribute("dir", "ltr"));
  await expect.poll(glyph).toBe(plain);
});

test("on a phone the modal drawer opens on the right", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 });
  await rtl(page);
  await signIn(page);
  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("modal-drawer")).toBeVisible();
  // The slide-in has finished once the panel rests against the right edge.
  await expect.poll(async () => (await box(page, "modal-drawer")).x + (await box(page, "modal-drawer")).width).toBeGreaterThan(388);
});

// 2296 M1 (FR-001, FR-008): the user's bubble sits at the end and the assistant's avatar at the start;
// right to left swaps the sides.
test("the user's bubble and the assistant's avatar swap sides under right-to-left", async ({ page }) => {
  const sides = async () => {
    await openSeeded(page, "seedToolRun");
    const user = (await page.getByRole("group", { name: "You" }).last().boundingBox())!;
    const avatar = (await page.getByTestId("avatar-mark").last().boundingBox())!;
    return { user: centre(user), avatar: centre(avatar) };
  };
  await rtl(page);
  const mirrored = await sides();
  expect(mirrored.user).toBeLessThan(mirrored.avatar);
});

test("the user's bubble is at the end and the avatar at the start in left-to-right", async ({ page }) => {
  await openSeeded(page, "seedToolRun");
  const user = (await page.getByRole("group", { name: "You" }).last().boundingBox())!;
  const avatar = (await page.getByTestId("avatar-mark").last().boundingBox())!;
  expect(centre(user)).toBeGreaterThan(centre(avatar));
});

// 2296 M4 (T033, SC-004): the subagent group line and the attention card mirror under right to left,
// and pass axe.
test("the subagent group line and permission card mirror and pass axe", async ({ page }) => {
  await rtl(page);
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await page.getByLabel("Prompt", { exact: true }).fill("subagent permission");
  await page.getByRole("button", { name: "Send", exact: true }).click();
  const card = page.getByTestId("permission-card");
  await expect(card).toBeVisible();
  // The attention edge sits on the start side, which is the right under right to left.
  const edges = await card.evaluate((n) => ({ left: parseFloat(getComputedStyle(n).borderLeftWidth), right: parseFloat(getComputedStyle(n).borderRightWidth) }));
  expect(edges.right).toBeGreaterThan(edges.left);
  const result = await new AxeBuilder({ page })
    .include('[data-testid="spawn-group"]')
    .include('[data-testid="permission-card"]')
    .withRules(["color-contrast", "button-name", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value", "aria-valid-attr"])
    .analyze();
  expect(result.violations).toEqual([]);
});

// #3030: the message box, the status under the list and its mark on the rail mirror too.
test("the message box and the desk's status mirror and pass axe", async ({ page }) => {
  await rtl(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await signInToDesk(page, "/?mock-coordinators=alpha,beta");
  const x = async (id: string) => (await page.getByTestId(id).boundingBox())!.x;
  // The rows of the list and the rail name their badge in words ("13 wait for you") where they show a number,
  // as every badge there does, so that one rule is left out there; the box and the top bar pass every rule.
  const axe = async (region: string, without: string[] = []) => {
    const result = await new AxeBuilder({ page }).include(`[data-testid="${region}"]`).disableRules(without).analyze();
    expect(result.violations.map((v) => v.id)).toEqual([]);
  };
  expect(await x("composer-attach")).toBeGreaterThan(await x("composer-menu"));
  expect(await x("composer-menu")).toBeGreaterThan(await x("composer-send"));
  expect(await x("desk-status-connection")).toBeGreaterThan(await x("desk-status-daemons"));
  await axe("composer");
  await axe("drawer", ["label-content-name-mismatch"]);
  await page.getByTestId("nav-toggle").click();
  await page.getByTestId("desk-status-mark").focus();
  await expect(page.getByTestId("tooltip")).toBeInViewport({ ratio: 1 });
  await axe("rail", ["label-content-name-mismatch"]);
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page.getByTestId("composer-menu")).toBeVisible();
  expect(await x("composer-menu")).toBeGreaterThan(await x("composer-send"));
  await axe("composer");
  await axe("top-app-bar");
});

// #2778 T016: the coordinator desk under right to left keeps its regions and passes axe.
test("the coordinator desk mirrors and passes axe", async ({ page }) => {
  await rtl(page);
  await signInToDesk(page);
  await createCoordinator(page, "rtl-c");
  await page.getByTestId("coordinator-tab-children").click();
  await expect(page.getByTestId("coordinator-children")).toBeVisible();
  const axe = async () => {
    const result = await new AxeBuilder({ page })
      .include('[data-testid="desk"]')
      .withRules(["color-contrast", "button-name", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value", "aria-valid-attr"])
      .analyze();
    expect(result.violations.map((v) => v.id)).toEqual([]);
  };
  // #2778 T053: with child rows and a question, so the panes' rows mirror too.
  await seedChildren(page);
  const state = await page.getByTestId("child-state-u1").boundingBox();
  const chip = await page.getByTestId("child-project-u1").boundingBox();
  // Right to left: the columns run from the right, so the Project column follows State to its left.
  expect(chip!.x).toBeLessThan(state!.x);
  await axe();
  // #2989: the right column is at the left of the chat, and on a phone the badge and menu at the left of the name.
  const column = (await page.getByTestId("desk-side").boundingBox())!;
  expect(column.x).toBeLessThan((await page.getByTestId("coordinator-children").boundingBox())!.x);
  const size = page.viewportSize()!;
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page.getByTestId("desk-item-area")).toBeVisible();
  expect((await page.getByTestId("desk-needs-badge").boundingBox())!.x).toBeLessThan((await page.getByTestId("coordinator-state").boundingBox())!.x);
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true);
  await axe();
  await page.setViewportSize(size);
  // The board shares the Workers view's choice and is checked without the column.
  await page.getByTestId("desk-side-toggle").click();
  // #2814: the board's columns, its items and their controls mirror too.
  await seedBoard(page);
  const menu = await page.getByTestId("task-menu-t3").boundingBox();
  const title = await page.getByTestId("task-title-t3").boundingBox();
  expect(menu!.x).toBeLessThan(title!.x);
  await axe();
  // #2814 US4: the decision dialog's buttons run from right to left.
  await openDecision(page);
  const cancelBox = (await page.getByTestId("decision-cancel").boundingBox())!;
  const submitBox = (await page.getByTestId("decision-submit").boundingBox())!;
  expect(submitBox.x).toBeLessThan(cancelBox.x);
  const inDialog = await new AxeBuilder({ page }).include('[data-testid="decision-dialog"]').withRules(["color-contrast", "button-name", "label"]).analyze();
  expect(inDialog.violations.map((v) => v.id)).toEqual([]);
});
