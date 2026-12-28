// The Changes view against the mock (#2121, #2098 US1 and US2): the UI behaviour the real-stack suite used
// to assert, here with no daemon: the header, the rows, the keyboard, Polish and a narrow viewport. The
// mock's worktree is compared with `main` and the project root with HEAD (packages/protocol/src/mock/fixture.ts).
import { expect, test, type Page } from "@playwright/test";
import { signIn, startInLocale } from "./helpers";

const rows = (page: Page) => page.getByTestId("changed-file");

/** Opens Changes from the first project's default location (the root) or its second worktree. */
async function openChanges(page: Page, root: boolean, label = (name: string) => `Show changes of ${name}`, rootName = "default worktree"): Promise<void> {
  await signIn(page);
  // Below 600 px the tree is in the modal drawer (2174 FR-005).
  if ((await page.getByTestId("drawer").count()) === 0) await page.getByTestId("nav-toggle").click();
  const name = root ? rootName : "feature-2";
  await page.getByTestId("sidebar-tree").getByRole("button", { name: label(name) }).first().click();
  await expect(page.getByTestId("changes-view")).toBeVisible();
}

test("a worktree: the header against its base, the rows and the diff of each kind of file", async ({ page }) => {
  await openChanges(page, false);
  await expect(rows(page)).toHaveCount(6);
  await expect(page.getByTestId("changes-base")).toContainText("main");
  await expect(page.getByTestId("changes-ahead-behind")).toBeVisible();
  await expect(rows(page).filter({ hasText: "docs/guide.md" })).toContainText("untracked");
  await expect(rows(page).filter({ hasText: "lib/old.ts → lib/renamed.ts" })).toBeVisible();
  await expect(rows(page).filter({ hasText: "assets/logo.png" })).toContainText("binary");

  await rows(page).filter({ hasText: "src/app.ts" }).click();
  await expect(page.getByTestId("diff-line-removed")).toContainText("run(1);");
  await expect(page.getByTestId("diff-line-added")).toContainText("run(2);");
  await rows(page).filter({ hasText: "docs/guide.md" }).click();
  await expect(page.getByTestId("diff-line-added")).toHaveCount(3);
  await rows(page).filter({ hasText: "assets/logo.png" }).click();
  await expect(page.getByTestId("diff-note")).toHaveText("Binary file: no content is shown.");
});

test("the project root is compared with HEAD: no base branch, no ahead or behind", async ({ page }) => {
  await openChanges(page, true);
  await expect(rows(page)).toHaveCount(1);
  await expect(page.getByTestId("changes-base")).toHaveText("uncommitted changes against HEAD");
  await expect(page.getByTestId("changes-ahead-behind")).toHaveCount(0);
});

test("a row is selected with Enter and the arrow keys move the selection, the diff following", async ({ page }) => {
  await openChanges(page, false);
  await expect(rows(page)).toHaveCount(6);
  await rows(page).first().focus();
  await page.keyboard.press("Enter");
  await expect(rows(page).first()).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("ArrowDown");
  await expect(rows(page).nth(1)).toHaveAttribute("aria-selected", "true");
  await expect(rows(page).nth(1)).toBeFocused();
  await expect(rows(page).first()).toHaveAttribute("aria-selected", "false");
  await expect(page.getByTestId("changes-diff")).not.toContainText("Select a file");
});

test("Polish at a narrow viewport: the header and the close button are translated and reachable", async ({ page }) => {
  await page.setViewportSize({ width: 420, height: 800 });
  await startInLocale(page, "pl");
  await openChanges(page, true, (name) => `Pokaż zmiany w ${name}`, "domyślny worktree");
  await expect(page.getByTestId("changes-base")).toHaveText("niezatwierdzone zmiany względem HEAD");
  await expect(page.getByTestId("changes-close")).toHaveAttribute("aria-label", "Zamknij widok zmian");
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
  await page.getByTestId("changes-close").click();
  await expect(page.getByTestId("changes-view")).toHaveCount(0);
});

test("review a worktree (#2061 M5f1): comment a line, mark the file reviewed, send the draft", async ({ page }) => {
  await openChanges(page, false);
  await expect(page.getByTestId("review-progress")).toHaveText("0 of 6 files reviewed");
  await rows(page).filter({ hasText: "src/app.ts" }).click();
  await page.getByRole("button", { name: "Comment on new line 2" }).click();
  await page.getByRole("textbox", { name: "Comment" }).fill("Why 2?");
  await page.getByTestId("comment-save").click();
  await expect(page.getByTestId("review-comment")).toContainText("Why 2?");
  await expect(page.getByTestId("review-comment")).toContainText("Draft");
  await expect(page.getByTestId("review-drafts")).toHaveText("1 draft comment");

  await page.getByTestId("review-mark").click();
  await expect(rows(page).filter({ hasText: "src/app.ts" }).getByTestId("changed-file-review")).toHaveText("reviewed");
  await expect(page.getByTestId("review-progress")).toHaveText("1 of 6 files reviewed");

  await page.getByTestId("review-send").click();
  await expect(page.getByTestId("review-comment")).toContainText("Sent");
  await expect(page.getByTestId("review-drafts")).toHaveText("No draft comments");
  await expect(page.getByTestId("review-send")).toBeDisabled();
});

test("review a pull request (#2061 M5f2): switch to it, comment a line, mark the file, send", async ({ page }) => {
  await openChanges(page, false);
  await page.getByTestId("changes-source-pr").click();
  await expect(page.getByTestId("changes-pr-title")).toContainText(/^Pull request #\d+: /);
  await expect(rows(page)).toHaveCount(5);
  await expect(page.getByTestId("review-progress")).toHaveText("0 of 5 files reviewed");
  await rows(page).filter({ hasText: "src/app.ts" }).click();
  await expect(page.getByTestId("changes-pr-head")).toHaveText("Diff read at commit abababa");
  await page.getByRole("button", { name: "Comment on new line 2" }).click();
  await page.getByRole("textbox", { name: "Comment" }).fill("Why 2 on the PR?");
  await page.getByTestId("comment-save").click();
  await expect(page.getByTestId("review-comment")).toContainText("Why 2 on the PR?");
  await expect(page.getByTestId("review-drafts")).toHaveText("1 draft comment");

  await page.getByTestId("review-mark").click();
  await expect(page.getByTestId("review-progress")).toHaveText("1 of 5 files reviewed");
  await page.getByTestId("review-send").click();
  await expect(page.getByTestId("review-comment")).toContainText("Sent");

  // The working tree keeps its own comments and marks.
  await page.getByTestId("changes-source-worktree").click();
  await expect(rows(page)).toHaveCount(6);
  await expect(page.getByTestId("review-progress")).toHaveText("0 of 6 files reviewed");
  await expect(page.getByTestId("review-drafts")).toHaveText("No draft comments");
});

test("the review drawer and hand marks (#2061 M5f3): a range comment, open from the drawer, mark applied, discard", async ({ page }) => {
  await openChanges(page, false);
  await rows(page).filter({ hasText: "src/app.ts" }).click();
  await page.getByRole("button", { name: "Comment on new line 1" }).click();
  await page.getByRole("button", { name: "Comment on new line 3" }).click({ modifiers: ["Shift"] });
  await expect(page.getByTestId("comment-editor-range")).toHaveText("new lines 1–3");
  await page.getByTestId("comment-input").fill("whole block");
  await page.getByTestId("comment-save").click();
  await expect(page.getByTestId("review-comment")).toContainText("new lines 1–3");

  await page.getByTestId("review-drawer-toggle").click();
  await expect(page.getByTestId("review-drawer-toggle")).toHaveText("Comments (1)");
  await expect(page.getByTestId("drawer-comment")).toContainText("whole block");
  await rows(page).filter({ hasText: "docs/guide.md" }).click();
  await page.getByTestId("drawer-open").click();
  await expect(rows(page).filter({ hasText: "src/app.ts" })).toHaveAttribute("aria-selected", "true");
  await expect(page.getByTestId("changes-diff").getByTestId("review-comment")).toContainText("whole block");

  await page.getByTestId("review-send").click();
  await expect(page.getByTestId("drawer-comment")).toContainText("Sent");
  await page.getByTestId("drawer-applied").click();
  await expect(page.getByTestId("drawer-comment")).toContainText("Applied");
  await expect(page.getByTestId("drawer-applied")).toHaveCount(0);

  await page.getByRole("button", { name: "Comment on new line 2" }).click();
  await page.getByTestId("comment-input").fill("another");
  await page.getByTestId("comment-save").click();
  await page.getByTestId("drawer-discard").click();
  await page.getByTestId("drawer-discard-yes").click();
  await expect(page.getByTestId("review-drawer-toggle")).toHaveText("Comments (1)");
});

// 2174 T032 (US9 scenarios 1-2, FR-030): Changes opens on its first file's diff, beside the list.
test("opens on the first file's diff, under the list in the drawer at 1440 px", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await openChanges(page, false);
  await expect(rows(page).first()).toHaveAttribute("aria-selected", "true");
  await expect(page.getByLabel("Diff of docs/guide.md")).toBeVisible();
  await expect(page.getByTestId("diff-line-added")).toHaveCount(3);
  const list = await page.getByTestId("changes-list").boundingBox();
  const diff = await page.getByTestId("changes-diff").boundingBox();
  expect(list && diff && diff.y >= list.y + list.height).toBe(true);
});

test("beside a session: the drawer opens on demand and closing it keeps the conversation (#2381 M5.5)", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  const title = page.getByTestId("session-title");
  await expect(title).toBeVisible();
  await expect(page.getByTestId("changes-panel")).toHaveCount(0);
  await page.getByTestId("breadcrumb-worktree").click();
  const panel = page.getByTestId("changes-panel");
  await expect(panel.getByTestId("changes-view")).toBeVisible();
  await expect(title).toBeVisible();
  const conversation = (await page.getByTestId("overview-pane").boundingBox())!;
  const drawer = (await panel.boundingBox())!;
  expect(drawer.x).toBeGreaterThanOrEqual(conversation.x + conversation.width - 1);
  expect(Math.round(drawer.x + drawer.width)).toBe(1280);
  await page.getByTestId("changes-close").click();
  await expect(panel).toHaveCount(0);
  await expect(title).toBeVisible();
  await expect(page).toHaveURL(/session=/);
  await expect(page).not.toHaveURL(/changes=/);
});

test("in a narrow window the changes fill the pane instead of a drawer (#2381 M5.5)", async ({ page }) => {
  await page.setViewportSize({ width: 420, height: 800 });
  await openChanges(page, false);
  await expect(page.getByTestId("changes-panel")).toHaveCount(0);
  await expect(page.getByTestId("overview-card")).toHaveCount(0);
});

test("a saved address of a session with its changes opens both, and Back closes the drawer only", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await expect(page.getByTestId("session-title")).toBeVisible();
  await page.getByTestId("breadcrumb-worktree").click();
  await expect(page.getByTestId("changes-panel")).toBeVisible();
  await page.goBack();
  await expect(page.getByTestId("changes-panel")).toHaveCount(0);
  await expect(page.getByTestId("session-title")).toBeVisible();
});

test("the session's Back goes to the list past the drawer, and a resize keeps a comment being typed", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await page.getByTestId("breadcrumb-worktree").click();
  await rows(page).first().click();
  await page.getByRole("button", { name: "Comment on new line 1" }).click();
  await page.getByRole("textbox", { name: "Comment" }).fill("kept");
  await page.setViewportSize({ width: 1000, height: 800 });
  await expect(page.getByTestId("changes-panel")).toHaveCount(0);
  await expect(page.getByRole("textbox", { name: "Comment" })).toHaveValue("kept");
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(page.getByRole("textbox", { name: "Comment" })).toHaveValue("kept");
  await page.getByTestId("session-back").click();
  await expect(page).not.toHaveURL(/session=|changes=/);
});

test("closing the drawer beside the Overview leaves it scrolled where it was", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await signIn(page);
  const scroller = page.getByTestId("home-scroll");
  await scroller.evaluate((n) => void (n.scrollTop = 600));
  await page.getByTestId("sidebar-tree").getByRole("button", { name: "Show changes of feature-2" }).first().click();
  await expect(page.getByTestId("changes-panel")).toBeVisible();
  await expect.poll(() => scroller.evaluate((n) => n.scrollTop)).toBe(600);
  await page.getByTestId("changes-close").click();
  await expect(page.getByTestId("changes-panel")).toHaveCount(0);
  await expect.poll(() => scroller.evaluate((n) => n.scrollTop)).toBe(600);
});

/** The first transcript entry in view: its text and where it stands from the view's top. */
const firstInView = (page: Page) =>
  page.getByTestId("transcript-scroll").evaluate((scroller) => {
    const top = scroller.getBoundingClientRect().top;
    const entry = Array.from(scroller.querySelectorAll('[data-testid="transcript-entry"]')).find((e) => e.getBoundingClientRect().bottom > top);
    return entry ? { text: entry.textContent, offset: Math.round(entry.getBoundingClientRect().top - top) } : null;
  });
const fromBottom = (page: Page) => page.getByTestId("transcript-scroll").evaluate((n) => Math.round(n.scrollHeight - n.scrollTop - n.clientHeight));
const seedLong = (page: Page) => page.evaluate(() => (globalThis as unknown as { __micoldMock: { seedLongTranscript(session: string): void } }).__micoldMock.seedLongTranscript("d1-p1-l1-s1"));

/** A session with a long history, open and at its newest message. */
async function openLongSession(page: Page, width: number): Promise<void> {
  await page.setViewportSize({ width, height: 800 });
  await signIn(page);
  await seedLong(page);
  await page.getByTestId("session-row").first().click();
  await expect(page.getByTestId("transcript-scroll")).toContainText("Echo: long history");
  await expect.poll(() => fromBottom(page)).toBeLessThanOrEqual(1);
}

for (const [name, width] of [["beside the session", 1280], ["filling the pane", 700]] as const) {
  test(`Changes ${name} keeps the transcript where the reader left it (#3046)`, async ({ page }) => {
    await openLongSession(page, width);
    await page.getByTestId("transcript-scroll").evaluate((n) => void (n.scrollTop = n.scrollHeight / 2));
    await expect(page.getByTestId("transcript-jump")).toBeVisible();
    await page.waitForTimeout(500); // the parts near the view are mounted in full
    const read = (await firstInView(page))!;
    const kept = async () => {
      await expect.poll(async () => (await firstInView(page))?.text).toBe(read.text);
      await page.waitForTimeout(500); // nothing moves it afterwards
      const now = (await firstInView(page))!;
      expect(now.text).toBe(read.text);
      expect(Math.abs(now.offset - read.offset)).toBeLessThanOrEqual(2);
    };
    const open = async () => {
      await page.getByTestId("breadcrumb-worktree").click();
      await expect(page.getByTestId("changes-view")).toBeVisible();
    };

    await open();
    if (width === 1280) await kept();
    await page.getByTestId("changes-close").click();
    await expect(page.getByTestId("changes-view")).toHaveCount(0);
    await kept();

    await open();
    await page.goBack();
    await expect(page.getByTestId("changes-view")).toHaveCount(0);
    await kept();
  });
}

test("Changes leaves a reader at the bottom following new messages (#3046)", async ({ page }) => {
  await openLongSession(page, 1280);
  await page.getByTestId("breadcrumb-worktree").click();
  await expect(page.getByTestId("changes-view")).toBeVisible();
  await expect.poll(() => fromBottom(page)).toBeLessThanOrEqual(1);
  await page.getByTestId("changes-close").click();
  await expect(page.getByTestId("changes-view")).toHaveCount(0);
  await seedLong(page);
  await page.waitForTimeout(500);
  await expect.poll(() => fromBottom(page)).toBeLessThanOrEqual(1);
  await expect(page.getByTestId("transcript-jump")).toHaveCount(0);
});
