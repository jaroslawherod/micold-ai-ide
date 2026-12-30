// Pseudo-locale run (#1735, US5, SC-004, T056): every visible string is transformed (accented and
// bracketed by the pseudo-locale), the text grows by about 40 percent, and no state indicator is
// clipped by the growth.
import { expect, test, type Page } from "@playwright/test";
import { boardTask, createCoordinator, openSettings, pushChange, seedChildren, openDecision, seedBoard, pickLocale, signIn, signInToDesk, startInLocale, taskAction } from "./helpers";

/** The texts under `testId` that look like an untransformed English sentence. */
function plainTextIn(page: Page, testId: string): Promise<string[]> {
  return page.getByTestId(testId).evaluate((root) => {
    const texts: string[] = [];
    const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) texts.push((n.textContent ?? "").trim());
    // Catalog strings carry an accented letter; data (names, ids, glyphs) does not look like a sentence.
    return texts.filter((t) => /^[A-Z][a-z]+( [a-z]+)+[.?]?$/.test(t));
  });
}

test("the pseudo-locale transforms every string and clips no indicator", async ({ page }) => {
  await signIn(page);
  const english = await page.evaluate(() => document.body.innerText.length);
  await pickLocale(page, "Pseudo (test)");
  await expect(page.locator("html")).toHaveAttribute("lang", "en");
  await expect(page.getByTestId("state-text").first()).not.toHaveText("Working");
  // Catalog strings carry an accented letter; data (names, branches, counts) is not from the catalog.
  const plain = await page.getByTestId("state-text").evaluateAll((els) => els.map((e) => e.textContent ?? "").filter((t) => /^[A-Za-z ]+$/.test(t)));
  expect(plain).toEqual([]);
  const pseudo = await page.evaluate(() => document.body.innerText.length);
  expect(pseudo).toBeGreaterThan(english);
  const clipped = await page.getByTestId("state-indicator").evaluateAll((els) =>
    els.filter((el) => {
      const r = el.getBoundingClientRect();
      const text = el.querySelector('[data-testid="state-text"]') as HTMLElement | null;
      return !text || text.scrollWidth > text.clientWidth + 1 || r.width === 0;
    }).length,
  );
  expect(clipped).toBe(0);
});

// #2061 T028 (SC-005 for this slice): the new-session dialog, the terminal view and the end dialog
// show no untransformed catalog string.
test("the pseudo-locale transforms the new-session dialog, the terminal view and the end dialog", async ({ page }) => {
  await startInLocale(page, "pseudo");
  await signIn(page);
  const plainIn = (testId: string) => plainTextIn(page, testId);
  await page.getByTestId("new-session-fab").click();
  await expect(page.getByTestId("new-session-dialog")).toBeVisible();
  expect(await plainIn("new-session-dialog")).toEqual([]);
  await page.getByTestId("new-session-next").click();
  await expect(page.getByTestId("new-session-agent")).toBeVisible();
  expect(await plainIn("new-session-dialog")).toEqual([]);
  // The daemon's default kind is an agent (2174 FR-010): pick Terminal, the last segment, for the terminal view.
  await page.getByTestId("new-session-dialog").getByRole("radio").last().click();
  await page.getByTestId("new-session-dialog").getByRole("button").last().click();
  await expect(page.getByTestId("terminal-view")).toBeVisible();
  await page.getByTestId("terminal-screen").click();
  await page.keyboard.type("echo hello");
  await page.keyboard.press("Enter");
  await expect(page.locator(".xterm-rows")).toContainText("echo hello");
  // Rename (T042): offered on a worktree session; its dialog is translated too.
  await page.getByTestId("session-menu").click();
  if (await page.getByTestId("rename-session-action").count()) {
    await page.getByTestId("rename-session-action").click();
    await expect(page.getByTestId("rename-session-dialog")).toBeVisible();
    expect(await plainIn("rename-session-dialog")).toEqual([]);
    await page.getByTestId("rename-session-dialog").getByRole("button").first().click();
    await expect(page.getByTestId("rename-session-dialog")).toHaveCount(0);
    await page.getByTestId("session-menu").click();
  }
  expect(await plainIn("terminal-view")).toEqual([]);
  await page.getByTestId("end-session-action").click();
  await expect(page.getByTestId("end-session-dialog")).toBeVisible();
  expect(await plainIn("end-session-dialog")).toEqual([]);
  await page.getByTestId("end-session-dialog").getByRole("button").last().click();
  await expect(page.getByTestId("terminal-view")).toHaveCount(0);
});

// #2061 T054: the Structured choice, the transcript and the composer show no untransformed string.
test("the pseudo-locale transforms the structured choice, the transcript and the composer", async ({ page }) => {
  await startInLocale(page, "pseudo");
  await signIn(page);
  await page.getByTestId("new-session-fab").click();
  const dialog = page.getByTestId("new-session-dialog");
  await expect(dialog).toBeVisible();
  await page.getByTestId("new-session-next").click();
  await dialog.getByRole("radio", { name: "claude_code" }).click();
  // No checkbox: a structured-capable provider always starts structured (#2225).
  await expect(dialog.getByRole("checkbox")).toHaveCount(0);
  expect(await plainTextIn(page, "new-session-dialog")).toEqual([]);
  await dialog.getByRole("button").last().click();
  await expect(page.getByTestId("transcript-view")).toBeVisible();
  await page.getByTestId("composer-input").fill("ping");
  await page.getByTestId("composer-send").click();
  await expect(page.getByTestId("transcript-view")).toContainText("Echo: ping");
  expect(await plainTextIn(page, "transcript-view")).toEqual([]);
  // 2296: a tool card's status word comes from the catalog too, so the pseudo-locale transforms it.
  await page.getByTestId("composer-input").fill("permission please");
  await page.getByTestId("composer-send").click();
  const card = page.getByRole("button", { name: /^Bash, / });
  await expect(card).toBeVisible();
  await expect(card).not.toHaveAccessibleName(/Running$/);
  // 2296 M4 (T033): the subagent group line and the prompt's attention word come from the catalog.
  await page.getByTestId("composer-input").fill("subagent permission");
  await page.getByTestId("composer-send").click();
  await expect(page.getByTestId("spawn-group-line")).toBeVisible();
  await expect(page.getByTestId("permission-attention").last()).toBeVisible();
  // Plain text left is the mock's own data (the subagent's description), never a catalog string.
  expect(await plainTextIn(page, "spawn-group")).toEqual([]);
  await expect(page.getByTestId("permission-attention").last()).not.toHaveText("Needs your answer");
  // The group line keeps to one line however long the translation.
  const line = (await page.getByTestId("spawn-group-line").boundingBox())!;
  expect(line.height).toBeLessThan(30);
});

// #2061 T071: the add-project, forget-project and new-worktree dialogs show no untransformed string.
test("the pseudo-locale transforms the project and worktree dialogs", async ({ page }) => {
  await startInLocale(page, "pseudo");
  await signIn(page);
  for (const [action, testId, cancel] of [
    ["add-project-action", "add-project-dialog", "add-project-cancel"],
    ["new-worktree-action", "new-worktree-dialog", "new-worktree-cancel"],
    ["forget-project-action", "forget-project-dialog", "forget-project-cancel"],
  ] as const) {
    // Forget is in the project row's overflow menu (2174 FR-023).
    if (action === "forget-project-action") await page.getByTestId("project-actions").first().click();
    await page.getByTestId(action).first().click();
    await expect(page.getByTestId(testId)).toBeVisible();
    expect(await plainTextIn(page, testId)).toEqual([]);
    await page.getByTestId(cancel).click();
    await expect(page.getByTestId(testId)).toHaveCount(0);
  }
});

// #2061 T091: the sidebar's status and the session breadcrumb show no untransformed string.
test("the pseudo-locale transforms the sidebar status and the session header", async ({ page }) => {
  await startInLocale(page, "pseudo");
  await signIn(page);
  expect(await plainTextIn(page, "desk-status")).toEqual([]);
  await page.getByTestId("session-row").first().click();
  await expect(page.getByTestId("breadcrumb")).toBeVisible();
  expect(await plainTextIn(page, "session-content")).toEqual([]);
});

// #2061 T102, 2174 T072 (SC-009): every section of the Settings page shows no untransformed string;
// the language names stay as each language writes itself (FR-015).
test("the pseudo-locale transforms the Settings page", async ({ page }) => {
  // #3102: every text of a long page, more than half a minute in Firefox on a CI runner.
  test.slow();
  await startInLocale(page, "pseudo");
  await signIn(page);
  for (const section of ["account", "appearance", "projects", "coordinators", "integrations", "tokens"]) {
    await openSettings(page, section);
    if (section === "integrations") await expect(page.getByTestId("settings-pr-off").or(page.getByRole("switch").first())).toBeVisible();
    expect(await plainTextIn(page, "settings-page")).toEqual([]);
    while (new URL(page.url()).pathname.startsWith("/settings")) await page.goBack();
  }
  await openSettings(page, "appearance");
  await expect(page.getByRole("radio", { name: "English" })).toBeVisible();
  await expect(page.getByRole("radio", { name: "Polski" })).toBeVisible();
});

// 2174 T072 (SC-009): the top app bar, its account menu and the sign-in card show no untransformed string.
test("the pseudo-locale transforms the top app bar and the sign-in card", async ({ page }) => {
  await startInLocale(page, "pseudo");
  await page.goto("/");
  await expect(page.getByTestId("sign-in-card")).toBeVisible();
  expect(await plainTextIn(page, "sign-in-card")).toEqual([]);
  await page.getByTestId("sign-in-card").getByRole("button").first().click();
  await expect(page.getByTestId("top-app-bar")).toBeVisible();
  expect(await plainTextIn(page, "top-app-bar")).toEqual([]);
  const names = await page.getByTestId("top-app-bar").getByRole("button").evaluateAll((els) => els.map((e) => e.getAttribute("aria-label") ?? ""));
  expect(names.filter((n) => /^(Settings|Account|Hide navigation|Show navigation)$/.test(n))).toEqual([]);
  await page.getByTestId("account-menu").click();
  await expect(page.getByTestId("sign-out")).toBeVisible();
  await expect(page.getByTestId("sign-out")).not.toHaveText("Sign out");
});

// 2174 T021 (SC-009): the triage Overview, the sidebar status and the New session search show no
// untransformed string.
test("the pseudo-locale transforms the triage Overview and the New session search", async ({ page }) => {
  await startInLocale(page, "pseudo");
  await signIn(page);
  await expect(page.getByTestId("session-filters")).not.toContainText("Needs you");
  expect(await plainTextIn(page, "overview-pane")).toEqual([]);
  expect(await plainTextIn(page, "desk-status")).toEqual([]);
  const labels = await page.getByTestId("overview-pane").getByRole("button").evaluateAll((els) => els.map((e) => e.getAttribute("aria-label") ?? ""));
  expect(labels.filter((l) => /^Open /.test(l))).toEqual([]);
  await page.getByTestId("new-session-fab").click();
  const dialog = page.getByTestId("new-session-dialog");
  await expect(dialog).toBeVisible();
  const search = dialog.getByTestId("new-session-location-search");
  await search.fill("nothing like it");
  expect(await plainTextIn(page, "new-session-dialog")).toEqual([]);
  expect(await search.getAttribute("placeholder")).not.toBe("Search locations");
});

// 2174 T034 (SC-009): the composer's hint and effort chip, the terminal's placeholder and Paste, and
// the Changes view show no untransformed string.
test("the pseudo-locale transforms the composer, the terminal frame and the Changes view", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await startInLocale(page, "pseudo");
  await signIn(page);
  // The mock's first session of a location is an agent session, the second a terminal (fixture.ts).
  await page.getByTestId("session-row").first().click();
  await page.getByTestId("composer-input").focus();
  await expect(page.getByTestId("composer-hint")).toBeVisible();
  await expect(page.getByTestId("composer-hint")).not.toHaveText(/^Enter to send/);
  await expect(page.getByTestId("effort-chip")).not.toContainText("Effort");
  await expect(page.getByTestId("composer-attach")).not.toHaveText("Attach");
  // #2344 FR-010: the model chip's label is localised like the effort chip's.
  await expect(page.getByTestId("model-chip")).toBeVisible();
  await expect(page.getByTestId("model-chip")).not.toContainText("Default");
  await page.getByTestId("effort-chip").click();
  const items = await page.getByRole("menuitem").allTextContents();
  expect(items.length).toBeGreaterThan(0);
  expect(items.filter((t) => /^(Default|Low|Medium|High|Extra high|Max)$/.test(t))).toEqual([]);
  await page.keyboard.press("Escape");
  expect(await plainTextIn(page, "session-content")).toEqual([]);

  await page.getByTestId("session-row").nth(1).click();
  await expect(page.locator('[data-testid="terminal-placeholder"]:visible')).not.toHaveText("No output yet");
  await page.getByTestId("session-menu").click();
  await expect(page.getByTestId("terminal-paste")).not.toHaveText("Paste");
  await page.keyboard.press("Escape");
  expect(await plainTextIn(page, "session-content")).toEqual([]);

  // The first project's second worktree, feature-2 (its label is transformed, its name is data).
  await page.getByTestId("sidebar-tree").getByTestId("location-changes").and(page.locator('[aria-label*="feature-2"]')).first().click();
  await expect(page.getByTestId("changes-view")).toBeVisible();
  await expect(page.getByTestId("diff-line-added").first()).toBeVisible();
  expect(await plainTextIn(page, "changes-view")).toEqual([]);
});

// 2174 T095 (SC-009): the navigation drawer, the phone's modal drawer and a session's bar show no
// untransformed string.
test("the pseudo-locale transforms the navigation drawer, the modal drawer and a session's bar", async ({ page }) => {
  await startInLocale(page, "pseudo");
  await signIn(page);
  expect(await plainTextIn(page, "drawer")).toEqual([]);
  await page.getByTestId("session-row").first().click();
  await expect(page.getByTestId("session-title")).toBeVisible();
  const labels = await page.getByTestId("top-app-bar").getByRole("button").evaluateAll((els) => els.map((e) => e.getAttribute("aria-label") ?? ""));
  expect(labels.filter((l) => /^(Back to the Overview|More session actions)$/.test(l))).toEqual([]);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("modal-drawer")).toBeVisible();
  expect(await plainTextIn(page, "modal-drawer")).toEqual([]);
});

// 2174 T118 (SC-009) and M4a review B follow-up: the sidebar tree, plain and filtered, the navigation
// rail and the shortcut sheet show no untransformed string, in text or in accessible names.
test("the pseudo-locale transforms the sidebar tree and its filter, the rail and the shortcut sheet", async ({ page }) => {
  await startInLocale(page, "pseudo");
  await signIn(page);
  const names = (testId: string, role: "treeitem" | "button") =>
    page.getByTestId(testId).getByRole(role).evaluateAll((els) => els.map((e) => e.getAttribute("aria-label") ?? ""));
  // Row names are data plus catalog words ("branch", "sessions"): the catalog words must be transformed.
  const english = /, branch |\b\d+ sessions?\b|\b(Open|Changes|More actions)\b/;
  expect(await plainTextIn(page, "sidebar-tree")).toEqual([]);
  expect((await names("sidebar-tree", "treeitem")).filter((l) => english.test(l))).toEqual([]);
  await page.getByTestId("sidebar-filter").fill("feature-4");
  await expect(page.getByTestId("sidebar-tree").getByRole("treeitem", { name: /feature-4/ }).first()).toBeVisible();
  expect(await plainTextIn(page, "drawer")).toEqual([]);
  expect((await names("sidebar-tree", "treeitem")).filter((l) => english.test(l))).toEqual([]);
  await page.getByTestId("sidebar-filter").fill("zzz no row");
  expect(await plainTextIn(page, "drawer")).toEqual([]);
  await expect(page.getByText("No matches")).toHaveCount(0);
  await page.getByTestId("sidebar-filter").fill("");

  await page.getByTestId("nav-toggle").click();
  await expect(page.getByTestId("rail")).toBeVisible();
  expect(await plainTextIn(page, "rail")).toEqual([]);
  expect((await names("rail", "button")).filter((l) => /^(New session|Overview|Show navigation)$/.test(l))).toEqual([]);
  await expect(page.getByTestId("rail-destination-overview")).not.toHaveText("Overview");

  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
  await page.keyboard.press("Shift+Slash");
  await expect(page.getByTestId("shortcut-sheet")).toBeVisible();
  expect(await plainTextIn(page, "shortcut-sheet")).toEqual([]);
  await expect(page.getByTestId("shortcut-row-newSession")).not.toContainText("New session");
});

// #2778 T016: the coordinator list, the New coordinator dialog and the desk show no
// untransformed string.
test("the pseudo-locale transforms the coordinator list, its dialog and the desk", async ({ page }) => {
  await startInLocale(page, "pseudo");
  await signInToDesk(page);
  expect(await plainTextIn(page, "desk")).toEqual([]);
  // The status at its foot too (#3030).
  await expect(page.getByTestId("desk-status-daemons")).toBeVisible();
  expect(await plainTextIn(page, "drawer")).toEqual([]);
  // The panel it opens (3069 US2).
  await page.getByTestId("desk-status-line").click();
  await expect(page.getByTestId("desk-status-panel")).toBeVisible();
  expect(await plainTextIn(page, "desk-status-panel")).toEqual([]);
  await page.keyboard.press("Escape");
  await page.getByTestId("new-coordinator-action").click();
  await expect(page.getByTestId("new-coordinator-projects")).toBeVisible();
  expect(await plainTextIn(page, "new-coordinator-dialog")).toEqual([]);
  await page.keyboard.press("Escape");
  await createCoordinator(page, "pseudo-c");
  expect(await plainTextIn(page, "desk")).toEqual([]);
  // #2778 T053: the children and Needs-you panes with rows: states, chips, a question and its answers.
  await seedChildren(page);
  expect(await plainTextIn(page, "desk")).toEqual([]);
  await expect(page.getByTestId("child-state-u1")).not.toHaveText("waiting on you");
  // #2989: the phone's column, its item, summary and menu, and the state panel.
  const wide = page.viewportSize()!;
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page.getByTestId("needs-you-position")).toBeVisible();
  await expect(page.getByTestId("desk-workers-summary")).toBeVisible();
  expect(await plainTextIn(page, "desk")).toEqual([]);
  await expect(page.getByTestId("coordinator-composer-disabled")).toBeVisible();
  for (const view of ["needs", "board", "workers", "queue"]) {
    await page.getByTestId("desk-menu").click();
    await expect(page.getByTestId("coordinator-remove")).toBeVisible();
    // Drawn over the page: a catalog string has an accented letter.
    const items = await page.getByRole("menuitem").allInnerTexts();
    expect(items.length).toBeGreaterThanOrEqual(6);
    expect(items.filter((text) => /^[\x20-\x7e\s]*$/.test(text))).toEqual([]);
    await page.getByTestId(`desk-open-${view}`).click();
    await expect(page.getByTestId("desk-view-back")).toBeVisible();
    expect(await plainTextIn(page, "desk")).toEqual([]);
  }
  await page.getByTestId("desk-view-back").click();
  await page.setViewportSize(wide);
  // #2814: the board with an item per phase, every mark, a full column and one over its limit.
  await seedBoard(page);
  expect(await plainTextIn(page, "desk")).toEqual([]);
  // #2814 US4: the decision dialog.
  await openDecision(page);
  expect(await plainTextIn(page, "decision-dialog")).toEqual([]);
});

// #3061: the steps of a task and a refused report on its card, and the dialog with a step in each state.
test("the pseudo-locale transforms the steps of a task and a refused report", async ({ page }) => {
  await startInLocale(page, "pseudo");
  await signInToDesk(page);
  await createCoordinator(page, "pseudo-s");
  await seedBoard(page);
  const kinds = ["passed", "failed", "stopped", "under_way", "not_reached", "did_not_apply", "left_out"];
  const codes = ["exit", "could_not_run", "time_limit", "cut_off", "changes", "review_changed", "commit_changed", "labels", "paths", "flow", "replaced"];
  const why = { left_out: { why: "fast_path" } } as Record<string, object>;
  const base = { kind: "command", part: "default", at: null, attempts: 1, value: "7", reason: null, cut: false, commits: [{ repository: "app", commit: "1a2b3c4d5e6f" }], clean: false };
  const steps = [...kinds.map((kind) => ({ ...base, id: kind, name: "x", code: null, state: { kind, ...why[kind] } })), ...codes.map((code) => ({ ...base, id: code, name: "x", code, state: { kind: "failed" } }))];
  const reasons = ["fast_path", "red", "changes", "conflict", "passed_by"].map((left) => ({ action: `a-${left}`, column: "plan", state: { kind: "left_out", why: left }, steps: [] }));
  const actions = [...reasons, { action: "a-none", column: "implement", state: { kind: "nothing_to_do" }, steps: [] }, { action: "a-skip", column: "implement", state: { kind: "skipped", reason: "x" }, steps: [] }, { action: "a-runs", column: "done", state: { kind: "runs" }, steps }];
  await page.evaluate((answer) => (globalThis as unknown as { __micoldMock: { setTaskSteps(t: string, s: unknown): void } }).__micoldMock.setTaskSteps("p", answer), { version: "1.1", steps: { standing: null, actions } });
  const known = [{ kind: "never_ran" }, { kind: "under_way" }, { kind: "failed", cut: false }, { kind: "stopped", code: "changes", cut: false }, ...["passed", "did_not_apply"].flatMap((result) => [{ kind: "other_commit", result }, { kind: "other_commit", result, commit: "1a2b3c4d5e6f" }, { kind: "uncommitted", result }])];
  const refused_reports = [{ repository: "app", number: 5, commit: "1a2b3c4d5e6f", missing: known.map((one, at) => ({ action: "x", id: `${at}`, name: "x", known: one })) }];
  const standing = { action: "x", step: "x/1", name: "x", stopped: false };
  for (const more of [{ standing }, { standing: { ...standing, stopped: true, code: "changes" } }, {}]) {
    await pushChange(page, boardTask("p", "implement", 9, { steps: { known: true, version: "1.1", passed: 1, total: 2, ...more }, refused_reports }));
    expect(await plainTextIn(page, "task-p")).toEqual([]);
  }
  await (await taskAction(page, "p", "steps")).click();
  await expect(page.getByTestId("task-step-replaced")).toBeAttached();
  expect(await plainTextIn(page, "task-steps-dialog")).toEqual([]);
  await pushChange(page, boardTask("p", "ci", 9, { steps: { known: false }, refused_reports }));
  await expect(page.getByTestId("task-steps-unknown")).toBeVisible();
  expect(await plainTextIn(page, "task-steps-dialog")).toEqual([]);
  expect(await plainTextIn(page, "task-p")).toEqual([]);
});
