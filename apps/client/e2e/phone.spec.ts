// 2174 T082 (US2, FR-005, FR-030, FR-038, FR-043, SC-002): the phone's levels at 390 x 844 against
// the mock. The list level is the Overview with a floating New session FAB; a tapped session is the
// detail level alone, its header at the top; the back arrow and the browser's Back return to the list
// where it was scrolled to; the navigation icon opens the tree in a modal drawer.
import { expect, test, type Page } from "@playwright/test";
import { signIn, startInLocale } from "./helpers";

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signIn(page);
});

const list = (page: Page) => page.getByTestId("home-scroll");
const scrollTop = (page: Page) => list(page).evaluate((el) => el.scrollTop);

test("a tapped session's header is at the top with no scrolling, and the detail level has no FAB", async ({ page }) => {
  await page.getByTestId("overview-session").first().click();
  // The session's title is in the top bar itself (3069).
  const title = (await page.getByTestId("top-app-bar").getByTestId("session-title").boundingBox())!;
  expect(title.y + title.height).toBeLessThanOrEqual(48);
  await expect(page.getByTestId("overview-grid")).toHaveCount(0);
  await expect(page.getByTestId("new-session-fab")).toHaveCount(0);
});

for (const how of ["back arrow", "browser Back"] as const) {
  test(`the ${how} returns to the list at its scroll position`, async ({ page }) => {
    await page.mouse.move(200, 400);
    await page.mouse.wheel(0, 600);
    await expect.poll(() => scrollTop(page)).toBeGreaterThan(500);
    // WebKit scrolls a wheel step smoothly: wait for the offset to settle before recording it.
    let before = -1;
    await expect
      .poll(async () => {
        const now = await scrollTop(page);
        const settled = now === before;
        before = now;
        return settled;
      })
      .toBe(true);
    // A row well inside the list's viewport: clicking one scrolled out of view makes Playwright scroll the list to it first,
    // and the list then rightly comes back where it was tapped, not at `before`.
    const rows = page.getByTestId("overview-session");
    const onScreen = await rows.evaluateAll((els) => {
      const box = document.querySelector('[data-testid="home-scroll"]')!.getBoundingClientRect();
      return els.findIndex((el) => {
        const r = el.getBoundingClientRect();
        return r.height > 0 && r.top >= box.top + box.height / 4 && r.bottom <= box.bottom - box.height / 4;
      });
    });
    expect(onScreen).toBeGreaterThanOrEqual(0);
    await rows.nth(onScreen).click();
    await expect(page.getByTestId("session-title")).toBeVisible();
    if (how === "back arrow") await page.getByTestId("session-back").click();
    else await page.goBack();
    await expect(page.getByTestId("overview-grid")).toBeVisible();
    await expect.poll(() => scrollTop(page)).toBe(before);
  });
}

test("the floating FAB does not cover the last row at the list's end", async ({ page }) => {
  await page.mouse.move(200, 400);
  await page.mouse.wheel(0, 100_000);
  await expect.poll(() => list(page).evaluate((el) => el.scrollTop + el.clientHeight >= el.scrollHeight - 1)).toBe(true);
  const fab = (await page.getByTestId("new-session-fab").boundingBox())!;
  const last = (await page.getByTestId("overview-card").last().boundingBox())!;
  expect(last.y + last.height).toBeLessThanOrEqual(fab.y);
});

test("the modal drawer takes focus, keeps it, and Escape, the scrim and Back close it, refocusing the navigation icon", async ({ page }) => {
  const toggle = page.getByTestId("nav-toggle");
  const open = async () => {
    await toggle.click();
    await expect(page.getByTestId("modal-drawer")).toBeVisible();
    await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest('[data-testid="coordinators-destination"]') || document.activeElement?.querySelector('[data-testid="coordinators-destination"]') !== null)).toBe(true);
  };
  await open();
  // The FAB is under the scrim: a press there lands on the scrim, not the FAB.
  const fab = (await page.getByTestId("new-session-fab").boundingBox())!;
  await page.mouse.click(fab.x + fab.width / 2, fab.y + fab.height / 2);
  await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
  await expect(page.getByTestId("new-session-dialog")).toHaveCount(0);
  await expect(toggle).toBeFocused();
  await open();
  for (let i = 0; i < 40; i++) await page.keyboard.press("Tab");
  expect(await page.evaluate(() => !!document.activeElement?.closest('[data-testid="modal-drawer"]'))).toBe(true);
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
  await expect(toggle).toBeFocused();
  await open();
  await page.goBack();
  await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
  await expect(page.getByTestId("overview-grid")).toBeVisible();
});

test("a dialog opened from the modal drawer keeps its own Tab order (Review A M3b F2)", async ({ page }) => {
  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("modal-drawer")).toBeVisible();
  await page.getByTestId("add-project-action").click();
  const dialog = page.getByTestId("add-project-dialog");
  await expect(dialog).toBeVisible();
  const inDialog = () => page.evaluate(() => !!document.activeElement?.closest('[data-testid="add-project-dialog"]'));
  // Tab runs inside the dialog and is not pulled back to the drawer behind it.
  await expect.poll(inDialog).toBe(true);
  for (let i = 0; i < 6; i++) {
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => !!document.activeElement?.closest('[data-testid="modal-drawer"]'))).toBe(false);
  }
});

test("a session chosen in the modal drawer closes it and opens the session", async ({ page }) => {
  await page.getByTestId("nav-toggle").click();
  await page.getByTestId("modal-drawer").getByTestId("session-row").first().click();
  await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
  await expect(page.getByTestId("session-title")).toBeVisible();
});

test("in Changes a tapped file opens as its own level, and its back arrow returns to the list", async ({ page }) => {
  await page.getByTestId("nav-toggle").click();
  await page.getByTestId("sidebar-tree").getByRole("button", { name: "Show changes of feature-2" }).first().click();
  await expect(page.getByTestId("changes-list")).toBeVisible();
  await expect(page.getByTestId("changes-diff")).toHaveCount(0);
  await page.getByTestId("changed-file").first().click();
  await expect(page.getByTestId("changes-diff")).toBeVisible();
  await expect(page.getByTestId("changes-list")).toHaveCount(0);
  expect(new URL(page.url()).searchParams.get("file")).toBeTruthy();
  await page.getByTestId("changes-file-back").click();
  await expect(page.getByTestId("changes-list")).toBeVisible();
});

// 2174 M3b review A round 1.
test("F1: the back arrow from a session opened over another session returns to the list", async ({ page }) => {
  await page.getByTestId("overview-session").first().click();
  await expect(page.getByTestId("session-title")).toBeVisible();
  await page.getByTestId("nav-toggle").click();
  await page.getByTestId("modal-drawer").getByTestId("session-row").nth(1).click();
  await expect(page.getByTestId("modal-drawer")).toHaveCount(0);
  await page.getByTestId("session-back").click();
  await expect(page.getByTestId("overview-grid")).toBeVisible();
  await expect(page.getByTestId("session-title")).toHaveCount(0);
});

test("F4: a file the Changes list does not hold shows the list, not an empty diff level", async ({ page }) => {
  await page.getByTestId("nav-toggle").click();
  await page.getByTestId("sidebar-tree").getByRole("button", { name: "Show changes of feature-2" }).first().click();
  await expect(page.getByTestId("changes-list")).toBeVisible();
  const url = new URL(page.url());
  url.searchParams.set("file", "no/such/file.ts");
  await page.evaluate((href) => {
    history.pushState(history.state, "", href);
    dispatchEvent(new PopStateEvent("popstate", { state: history.state }));
  }, url.toString());
  await expect(page.getByTestId("changes-list")).toBeVisible();
  await expect.poll(() => new URL(page.url()).searchParams.get("file")).toBeNull();
});

// #2232 US3 (FR-004, SC-003): a worktree picked in the modal drawer stays picked after the drawer
// closes by Escape, the scrim or Back: its row stays highlighted and New session opens on it.
for (const how of ["Escape", "the scrim", "browser Back"] as const) {
  test(`a worktree picked in the modal drawer is kept when ${how} closes it`, async ({ page }) => {
    const drawer = page.getByTestId("modal-drawer");
    await page.getByTestId("nav-toggle").click();
    // The last worktree is never the dialog's default choice.
    const row = drawer.getByTestId("location-row").last();
    const name = ((await row.getAttribute("aria-label")) ?? "").split(",")[0]!;
    await row.click();
    await expect(row).toHaveAttribute("aria-selected", "true");
    if (how === "Escape") await page.keyboard.press("Escape");
    else if (how === "browser Back") await page.goBack();
    else await page.mouse.click(380, 400);
    await expect(drawer).toHaveCount(0);
    await page.getByTestId("new-session-fab").click();
    const dialog = page.getByTestId("new-session-dialog");
    await expect(dialog.getByRole("radio", { name: new RegExp(`^${name}, project [^,]+, branch`), checked: true })).toBeVisible();
    await dialog.getByTestId("new-session-cancel").click();
    await page.getByTestId("nav-toggle").click();
    await expect(drawer.getByTestId("location-row").last()).toHaveAttribute("aria-selected", "true");
  });
}

// #2296 T028, #3030: the message box fits a phone, in English and with the longer Polish texts.
test("the composer fits the phone width in English and Polish", async ({ page }) => {
  const open = async () => {
    await page.getByTestId("nav-toggle").click();
    await page.getByTestId("modal-drawer").getByTestId("session-row").first().click();
  };
  await open();
  const fits = async () => {
    const bar = page.getByTestId("composer-box");
    await expect(bar).toBeVisible();
    const box = (await bar.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(390);
    await expect(page.getByTestId("composer-send")).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  };
  await fits();
  await startInLocale(page, "pl");
  await signIn(page);
  await open();
  await fits();
});

// #2344 (Principle VI): at 360 px the Model chip shows under the field and does not clip the prompt field.
test("at 360 px the composer's indicator is visible and leaves the prompt field whole", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.getByTestId("nav-toggle").click();
  await page.getByTestId("modal-drawer").getByTestId("session-row").first().click();
  const chip = page.getByTestId("composer-menu");
  await expect(chip).toBeVisible();
  const chipBox = (await chip.boundingBox())!;
  const input = (await page.getByTestId("composer-input").boundingBox())!;
  expect(chipBox.x).toBeGreaterThanOrEqual(0);
  expect(chipBox.x + chipBox.width).toBeLessThanOrEqual(360);
  // The chip sits below the field, not over it.
  expect(chipBox.y).toBeGreaterThanOrEqual(input.y + input.height);
  expect(input.x + input.width).toBeLessThanOrEqual(360);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
});
