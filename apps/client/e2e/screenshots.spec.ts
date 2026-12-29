// Screenshots for the visual pass (#1735, FR-021, SC-003, T057): the home route at 1280, 800 and
// 390 px in light and dark, in Chromium, to e2e/screenshots-out/ (gitignored;
// the committed e2e/screenshots/ are the recorded set of the visual pass). Also asserts the Overview's column
// count: one column under 600 px, the navigation drawer beside it from 600 px (2174 FR-005).
import { expect, test } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { BOARD_PROJECT, boardTask, createCoordinator, openDecision, openDeskPart, openSettings, provisionMock, pushChange, seedBoard, seedChildren, signIn, signInToDesk, startInLocale } from "./helpers";

// 2174 T061 (SC-007): the top app bar at 1440 x 900 is at most 48 px tall; the Settings page and the
// sign-in card are recorded beside the home route.
test("the top app bar is at most 48 px tall at 1440 x 900", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  await expect(page.getByRole("button", { name: /GitHub/ })).toBeVisible();
  await page.screenshot({ path: "e2e/screenshots-out/sign-in-1440.png" });
  await page.getByRole("button", { name: /GitHub/ }).click();
  const bar = (await page.getByTestId("top-app-bar").boundingBox())!;
  expect(bar.height).toBeLessThanOrEqual(48);
  expect(bar.width).toBeGreaterThanOrEqual(1440 - 1);
  await page.getByTestId("settings-open").click();
  await page.getByTestId("settings-section-appearance").click();
  await expect(page.getByTestId("theme-choice")).toBeVisible();
  await page.screenshot({ path: "e2e/screenshots-out/settings-1440.png" });
});

for (const scheme of ["light", "dark"] as const) {
  for (const width of [1280, 800, 390]) {
    test(`home at ${width} px, ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await page.setViewportSize({ width, height: 900 });
      await signIn(page);
      const columns = await page.getByTestId("overview-card").evaluateAll((cards) => new Set(cards.map((c) => Math.round(c.getBoundingClientRect().left))).size);
      const overview = (await page.getByTestId("overview-pane").boundingBox())!;
      if (width < 600) {
        expect(columns).toBe(1);
        await expect(page.getByTestId("drawer")).toHaveCount(0);
        await expect(page.getByTestId("new-session-fab")).toBeVisible();
      } else {
        const drawer = (await page.getByTestId("drawer").boundingBox())!;
        expect(overview.x).toBeGreaterThanOrEqual(drawer.x + drawer.width - 1);
      }
      // 2174 SC-007: the top app bar is at most 48 px tall.
      const bar = (await page.getByTestId("top-app-bar").boundingBox())!;
      expect(bar.height).toBeLessThanOrEqual(48);
      await page.screenshot({ path: `e2e/screenshots-out/home-${width}-${scheme}.png` });
      if (width < 600) {
        // The phone's modal drawer over the list (2174 FR-005).
        await page.getByTestId("nav-toggle").click();
        // It slides in, over the page mounted for its entry: the picture is of the drawer at rest in its place.
        const drawer = page.getByTestId("modal-drawer");
        await expect
          .poll(async () => {
            const at = async () => (await drawer.boundingBox())?.x;
            const before = await at();
            await page.waitForTimeout(250);
            return [before, await at()];
          })
          .toEqual([0, 0]);
        await page.screenshot({ path: `e2e/screenshots-out/home-${width}-${scheme}-drawer.png` });
      }
    });
  }
}

// 2174 T089 (FR-042, SC-002, SC-011 drawer part), 3069: the session's title in the top bar at 390 px; at
// 1440 x 900 the content pane is at least 1100 px wide beside the 300 px drawer, and the chrome above an
// open session's content is the 48 px bar alone.
for (const scheme of ["light", "dark"] as const) {
  test(`an open session at 1440 x 900 keeps the content pane wide and the chrome short, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await page.setViewportSize({ width: 1440, height: 900 });
    await signIn(page);
    await page.getByTestId("session-row").first().click();
    await expect(page.getByTestId("session-title")).toBeVisible();
    const drawer = (await page.getByTestId("drawer").boundingBox())!;
    const content = (await page.getByTestId("content-pane").boundingBox())!;
    const header = (await page.getByTestId("top-app-bar").boundingBox())!;
    expect(Math.round(drawer.width)).toBe(300);
    expect(content.width).toBeGreaterThanOrEqual(1100);
    expect(header.y + header.height).toBeLessThanOrEqual(48);
    await page.screenshot({ path: `e2e/screenshots-out/session-1440-${scheme}.png` });
  });

  // 2174 T109 (FR-042, SC-011 rail part): collapsed to the rail, the content pane gets the freed space.
  test(`an open session at 1440 x 900 with the rail gives the content pane at least 1340 px, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await page.setViewportSize({ width: 1440, height: 900 });
    await signIn(page);
    await page.getByTestId("session-row").first().click();
    await expect(page.getByTestId("session-title")).toBeVisible();
    await page.getByTestId("nav-toggle").click();
    const rail = (await page.getByTestId("rail").boundingBox())!;
    const content = (await page.getByTestId("content-pane").boundingBox())!;
    expect(rail.width).toBeLessThanOrEqual(80);
    expect(content.width).toBeGreaterThanOrEqual(1340);
    await page.screenshot({ path: `e2e/screenshots-out/session-rail-1440-${scheme}.png` });
  });

  test(`a session tapped at 390 px has its header at the top with no scrolling, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await page.setViewportSize({ width: 390, height: 844 });
    await signIn(page);
    await page.getByTestId("overview-session").first().click();
    await expect(page.getByTestId("session-title")).toBeVisible();
    const header = (await page.getByTestId("top-app-bar").boundingBox())!;
    expect(header.y).toBeGreaterThanOrEqual(0);
    expect(header.y + header.height).toBeLessThanOrEqual(48);
    expect(await page.evaluate(() => window.scrollY)).toBe(0);
    await page.screenshot({ path: `e2e/screenshots-out/session-390-${scheme}.png` });
  });
}


// 2296 M1: the conversation view with tool cards, recorded in both schemes.
for (const [width, scheme] of [[1280, "light"], [1280, "dark"], [390, "light"], [390, "dark"]] as const) {
  test(`a transcript with tool cards at ${width} px, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await page.setViewportSize({ width, height: 900 });
    await signIn(page);
    await page.evaluate(() => (globalThis as unknown as { __micoldMock: { seedToolEdgeCases(session: string): void } }).__micoldMock.seedToolEdgeCases("d1-p1-l1-s1"));
    if (width < 600) await page.getByTestId("nav-toggle").click();
    await page.getByTestId("session-row").first().click();
    await expect(page.getByRole("button", { name: "Bash, Failed" })).toHaveAttribute("aria-expanded", "true");
    await expect(page.getByTestId("status-pill")).toBeVisible();
    await page.screenshot({ path: `e2e/screenshots-out/transcript-${width}-${scheme}.png` });
  });
}

// 2310 T030 (SC-001, SC-003): both steps of New session, and a worktree row's hovered action, in light
// and dark at 1280 x 800, recorded for the visual pass.
for (const scheme of ["light", "dark"] as const) {
  test(`New session: the Picker, its Details and a hovered row action, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await page.setViewportSize({ width: 1280, height: 800 });
    await signIn(page);
    const row = page.getByTestId("sidebar-tree").getByRole("treeitem", { name: /^feature-2, branch/ }).first();
    await row.hover();
    await expect(row.getByTestId("location-new-session")).toBeVisible();
    await page.screenshot({ path: `e2e/screenshots-out/new-session-row-action-${scheme}.png` });
    await row.getByTestId("location-name").click();
    await page.getByTestId("new-session-fab").click();
    const dialog = page.getByTestId("new-session-dialog");
    await expect(dialog.getByTestId("new-session-picker")).toBeVisible();
    await page.screenshot({ path: `e2e/screenshots-out/new-session-picker-${scheme}.png` });
    await dialog.getByTestId("new-session-next").click();
    await expect(dialog.getByTestId("new-session-agent")).toBeVisible();
    await page.screenshot({ path: `e2e/screenshots-out/new-session-details-${scheme}.png` });
  });
}

// 2296 M4: a folded subagent group line with its attention-styled permission card, both schemes.
for (const scheme of ["light", "dark"] as const) {
  test(`a subagent group line and permission card at 1280 px, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await page.setViewportSize({ width: 1280, height: 900 });
    await signIn(page);
    await page.getByTestId("session-row").first().click();
    await page.getByLabel("Prompt", { exact: true }).fill("subagent permission");
    await page.getByRole("button", { name: "Send", exact: true }).click();
    await expect(page.getByTestId("permission-card")).toBeVisible();
    await page.screenshot({ path: `e2e/screenshots-out/subagent-permission-1280-${scheme}.png` });
  });
}

// #2778 T016: the coordinator desk and a project's repositories in light and dark, with axe's
// contrast, name and ARIA rules in each theme.
for (const scheme of ["light", "dark"] as const) {
  test(`coordinator desk and repositories, ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
    await page.setViewportSize({ width: 1280, height: 900 });
    await signInToDesk(page);
    await createCoordinator(page, `shot-${scheme}`);
    // #2778 T053: the children and Needs-you panes with rows, a PR chip and a question.
    await seedChildren(page);
    const rules = ["color-contrast", "button-name", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value", "aria-valid-attr"];
    const checkPage = async () => {
      const onPage = await new AxeBuilder({ page }).include('[data-testid="desk"]').withRules(rules).analyze();
      expect(onPage.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
    };
    await page.screenshot({ path: `e2e/screenshots-out/coordinator-children-1280-${scheme}.png` });
    await checkPage();
    // #2814: the board with an item per phase, every mark, a full column and one over its limit.
    await seedBoard(page);
    await page.screenshot({ path: `e2e/screenshots-out/coordinator-1280-${scheme}.png` });
    await checkPage();
    // #2814 US4: the decision dialog.
    await openDecision(page);
    await page.screenshot({ path: `e2e/screenshots-out/decision-1280-${scheme}.png` });
    const inDialog = await new AxeBuilder({ page }).include('[data-testid="decision-dialog"]').withRules([...rules, "label"]).analyze();
    expect(inDialog.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
    await page.getByTestId("decision-cancel").click();
    await expect(page.getByTestId("decision-dialog")).toHaveCount(0);
    await openSettings(page, "projects");
    const group = page.getByTestId("project-group-repositories-remote:github.com/acme-org/app");
    await expect(group).toBeVisible();
    await page.screenshot({ path: `e2e/screenshots-out/repositories-1280-${scheme}.png` });
    const onSettings = await new AxeBuilder({ page }).include('[data-testid^="project-repositories-"]').withRules(rules).analyze();
    expect(onSettings.violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual([]);
  });
}

// #2989 T033 (SC-005): the desk at every layout, running, empty, failed and read only, with axe's rules
// and nothing that scrolls sideways.
const DESK_RULES = ["color-contrast", "button-name", "label", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr-value", "aria-valid-attr", "aria-allowed-role", "aria-required-children", "aria-required-parent", "scrollable-region-focusable"];
for (const scheme of ["light", "dark"] as const) {
  for (const [width, height] of [[320, 700], [390, 844], [600, 844], [800, 800], [1024, 800], [1440, 900]] as const) {
    test(`the coordinator desk at ${width} px, ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await page.setViewportSize({ width, height });
      // The widest drawer of another screen, remembered.
      await page.addInitScript(() => window.localStorage.setItem("micold.drawer.width", "480"));
      const check = async (state: string) => {
        await page.screenshot({ path: `e2e/screenshots-out/desk-${state}-${width}-${scheme}.png` });
        const { violations } = await new AxeBuilder({ page }).withRules(DESK_RULES).analyze();
        expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`), state).toEqual([]);
        expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth), state).toBe(true);
      };
      await signInToDesk(page);
      await check("empty");
      await createCoordinator(page, "a-coordinator-with-a-rather-long-name-that-is-cut");
      const runtime = (value: Record<string, unknown>) =>
        pushChange(page, { kind: "upsert", entity: { type: "coordinator", value: { id: "coord-1", name: "a-coordinator-with-a-rather-long-name-that-is-cut", projects: [BOARD_PROJECT], runtime: value } } });
      await runtime({ attempts: 1, state: "failed", cause: "session_ended" });
      await check("failed");
      await runtime({ attempts: 1, state: "running", session: "d1-p1-l1-s1" });
      await expect(page.getByLabel("Prompt", { exact: true })).toBeVisible();
      for (const [at, id] of ["rq-1", "rq-2"].entries())
        await pushChange(page, {
          kind: "upsert",
          entity: { type: "question", value: { request_id: id, coordinator: "coord-1", asker_session: "u1-s", asker_unit: "u1", subject: "Which base branch?", body: "main has the fix, next has the new API", options: ["main", "next"], user_only: true, escalated: true, status: "pending", created_at: 1_700_000_000 + at } },
        });
      for (const [unit, state] of [["u1", "waiting_on_user"], ["u2", "ready_for_review"]] as const)
        await pushChange(page, { kind: "upsert", entity: { type: "child", value: { unit, coordinator: "coord-1", project: BOARD_PROJECT, workspace: ["app"], state, last_activity: 1_700_000_000, prs: [{ repository: "app", number: 41 }], ready_to_close: false } } });
      await pushChange(page, boardTask("t1", "todo", 1, { hold: { since: 1_700_000_000, by: { kind: "user", name: "Ann" } } }));
      // Whole without scrolling at the two sizes of SC-002; elsewhere it may scroll in its area.
      await expect(page.getByTestId("question-rq-1")).toBeInViewport({ ratio: width === 390 || width === 1440 ? 1 : 0.1 });
      await expect(page.getByLabel("Prompt", { exact: true })).toBeInViewport({ ratio: 1 });
      await check("running");
      if (width < 600) {
        for (const view of ["needs", "board", "workers", "queue"]) {
          await page.getByTestId("desk-menu").click();
          await page.getByTestId(`desk-open-${view}`).click();
          await expect(page.getByTestId("desk-view-back")).toBeVisible();
          for (const chip of view === "workers" ? await page.getByTestId(/^child-(project|pr)-u/).all() : []) {
            const box = (await chip.boundingBox())!;
            expect(box.x + box.width).toBeLessThanOrEqual(width);
            // The CI state is the chip's last word: it is not cut (R-COLOR-4).
            if (/^child-pr-/.test((await chip.getAttribute("data-testid"))!)) {
              await expect(chip).toContainText(/CI \w+$/);
              expect(await chip.evaluate((n) => Array.from(n.querySelectorAll("*")).every((e) => getComputedStyle(e).textOverflow !== "ellipsis" || e.scrollWidth <= e.clientWidth))).toBe(true);
            }
          }
          await check(`view-${view}`);
        }
        await page.getByTestId("desk-view-back").click();
        await page.getByTestId("nav-toggle").click();
        await expect(page.getByTestId("modal-drawer")).toBeVisible();
        await page.screenshot({ path: `e2e/screenshots-out/desk-drawer-${width}-${scheme}.png` });
        await page.keyboard.press("Escape");
      }
      if (width === 1440) {
        await page.getByTestId("nav-toggle").click();
        await page.getByTestId("rail-destination-coord-1").hover();
        await expect(page.getByTestId("tooltip")).toHaveText("a-coordinator-with-a-rather-long-name-that-is-cut");
        await check("rail");
        await page.mouse.move(700, 450);
        await page.getByTestId("rail-expand").click();
      }
      await provisionMock(page, "setRole", "viewer");
      await expect(page.getByTestId("coordinator-read-only")).toHaveCount(1);
      await check("read-only");
    });
  }
}

// #2381 M5.6: Settings wide and narrow, light and dark, for the pull request's before and after.
for (const scheme of ["light", "dark"] as const) {
  for (const width of [1280, 390]) {
    test(`settings at ${width} px, ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await page.setViewportSize({ width, height: 900 });
      await signIn(page);
      await openSettings(page, "appearance");
      await page.screenshot({ path: `e2e/screenshots-out/settings-${width}-${scheme}.png` });
      await page.getByTestId("settings-section-projects").click();
      await expect(page.getByTestId("settings-body-projects")).toBeInViewport();
      await page.screenshot({ path: `e2e/screenshots-out/settings-projects-${width}-${scheme}.png` });
    });
  }
}

// #2903 T020 (FR-004): cards that wait for a place in IMPLEMENT say their position, in both languages; the text
// wraps and is not cut.
for (const scheme of ["light", "dark"] as const) {
  for (const [locale, text] of [["en", "Paused: waits for a free place in Implement, position 12"], ["pl", "Wstrzymane: czeka na wolne miejsce w fazie Implementacja, pozycja 12"]] as const) {
    for (const [width, height] of [[390, 844], [1280, 900]] as const) {
      test(`a wait for IMPLEMENT shows its position at ${width} px, ${locale}, ${scheme}`, async ({ page }) => {
        await startInLocale(page, locale);
        await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
        await page.setViewportSize({ width, height });
        await signInToDesk(page);
        await createCoordinator(page, "board-c");
        await openDeskPart(page, "kanban");
        await pushChange(page, boardTask("a", "implement", 1));
        for (const [id, position] of [["b", 1], ["c", 12]] as const)
          await pushChange(page, boardTask(id, "plan", position + 1, { waiting: { cause: "phase", phase: "implement", position } }));
        // A phone shows one phase at a time.
        if (width < 600) await page.getByTestId(`board-${BOARD_PROJECT}-show-plan`).click();
        const wait = page.getByTestId("task-wait-c");
        await wait.scrollIntoViewIfNeeded();
        await expect(wait).toContainText(text);
        expect(await wait.evaluate((n) => [n, ...Array.from(n.querySelectorAll("*"))].every((e) => e.scrollWidth <= e.clientWidth || getComputedStyle(e).display === "inline"))).toBe(true);
        expect(await page.evaluate(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth)).toBe(true);
        await page.screenshot({ path: `e2e/screenshots-out/implement-position-${width}-${locale}-${scheme}.png` });
      });
    }
  }
}
