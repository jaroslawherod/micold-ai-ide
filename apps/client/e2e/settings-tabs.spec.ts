// #3109 (US1 to US3, FR-001 to FR-007, FR-010 to FR-012, FR-014, SC-001, SC-002, SC-004, SC-005): Settings has
// real tabs: one section on the page, the address as the selection, one Back out, text and place kept, nothing
// asked for a section before its tab is opened, the row by keyboard alone and on a phone, and no axe fault on
// any tab. Runs in chromium, firefox and webkit.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import type { MockControl } from "@micold/protocol/mock";
import { openSettings, openSettingsPage, provisionMock, signIn } from "./helpers";

const SECTIONS = ["account", "appearance", "projects", "coordinators", "integrations", "tokens", "users"] as const;
const APP = "remote:github.com/acme-org/app";

const tab = (page: Page, id: string) => page.getByTestId(`settings-section-${id}`);
const panel = (page: Page, id: string) => page.getByTestId(`settings-panel-${id}`);
const focused = (page: Page) => page.evaluate(() => document.activeElement?.getAttribute("data-testid") ?? "");

/** `id` is selected and its section is the only one a person, a keyboard or a screen reader finds. */
async function showsOnly(page: Page, id: string) {
  await expect(tab(page, id)).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("tab", { selected: true })).toHaveCount(1);
  await expect(page.getByRole("tabpanel")).toHaveCount(1);
  await expect(panel(page, id)).toBeVisible();
  await expect(page.locator('[data-testid^="settings-body-"]:visible')).toHaveCount(1);
  await expect(page.getByTestId(`settings-body-${id}`)).toBeVisible();
}

test("each tab shows its section alone, names it in the address, and one Back leaves", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await expect(page).toHaveURL(/session=/);
  const before = page.url();
  await openSettingsPage(page);
  await showsOnly(page, "account");
  for (const id of [...SECTIONS.slice(1), "projects"]) {
    await tab(page, id).click();
    await expect(page).toHaveURL(new RegExp(`section=${id}`));
    await showsOnly(page, id);
    await expect(page.getByRole("tabpanel", { name: await tab(page, id).innerText(), exact: true })).toBeVisible();
  }
  await page.goBack();
  await expect(page).toHaveURL(before);
  await expect(page.getByTestId("session-content")).toBeVisible();
});

test("a reload opens the tab the address names", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "integrations");
  await page.reload();
  await page.getByRole("button", { name: /GitHub/ }).click();
  await showsOnly(page, "integrations");
  await expect(page.locator('[data-testid^="settings-panel-"]')).toHaveCount(1);
});

test("text typed and not saved stays in two tabs", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "projects");
  const url = page.getByLabel("Repository URL of app");
  await url.fill("https://example.com/unsaved.git");
  await tab(page, "tokens").click();
  const name = page.getByTestId("settings-orchestrator-tokens").getByLabel("Token name", { exact: true });
  await name.fill("unsaved");
  await tab(page, "projects").click();
  await expect(url).toHaveValue("https://example.com/unsaved.git");
  await tab(page, "tokens").click();
  await expect(name).toHaveValue("unsaved");
});

test("a tab opens at its top the first time and where it was left after, with the row and the way back in place", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "projects");
  await expect(page.getByTestId(`project-group-git-${APP}`)).toBeVisible();
  const row = (await page.getByTestId("settings-index").boundingBox())!;
  const at = (id: string) => panel(page, id).evaluate((el) => el.scrollTop);
  await panel(page, "projects").evaluate((el) => void (el.scrollTop = 420));
  await expect.poll(() => at("projects")).toBe(420);
  // The panel notes the place on the scroll event of the next frames.
  await page.waitForTimeout(150);
  await tab(page, "tokens").click();
  await showsOnly(page, "tokens");
  expect(await at("tokens")).toBe(0);
  await tab(page, "projects").click();
  await showsOnly(page, "projects");
  await expect.poll(() => at("projects")).toBe(420);
  expect((await page.getByTestId("settings-index").boundingBox())!.y).toBe(row.y);
  await expect(page.getByTestId("settings-back")).toBeInViewport();
});

test("a tab left right after a scroll opens again where it was left", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "projects");
  await expect(page.getByTestId(`project-group-git-${APP}`)).toBeVisible();
  const top = () => panel(page, "projects").evaluate((el) => el.scrollTop);
  // It scrolls until it is hidden: the end of the scroll is told 100 ms later, and finds the hidden panel at 0.
  await panel(page, "projects").evaluate(async (el) => {
    const frame = () => new Promise((resolve) => requestAnimationFrame(resolve));
    el.scrollTop = 420;
    await frame();
    document.querySelector<HTMLElement>('[data-testid="settings-section-tokens"]')!.click();
    for (let y = 421; getComputedStyle(el).display !== "none"; y = 841 - y) {
      el.scrollTop = y;
      await frame();
    }
  });
  await showsOnly(page, "tokens");
  await page.waitForTimeout(150);
  await tab(page, "projects").click();
  await showsOnly(page, "projects");
  // 420 or 421: the last place noted before it was hidden.
  await expect.poll(async () => Math.abs((await top()) - 420.5)).toBe(0.5);
});

type MockHooks = Pick<MockControl, "requestLog" | "holdRequests" | "releaseRequests">;
/** The requests the page sent since the last look (mock builds only). */
const requests = (page: Page) => page.evaluate(() => (globalThis as unknown as { __micoldMock: MockHooks }).__micoldMock.requestLog());
/** What each section asks for when it is first opened. The token list is one for Projects and Tokens, so the first of them asks. */
const READS: Record<(typeof SECTIONS)[number], string[]> = {
  account: [],
  appearance: [],
  projects: ["listGithubTokens", "listProjectRegistry", "listProjectWarnings", "listUpstreamCredentials", "workerSettings"],
  coordinators: [],
  integrations: ["getLabelMapping", "getSettings"],
  tokens: ["getGithubTokens", "getHeldTokens", "listGithubTokens", "listInterruptedTasks", "listProjectRegistry", "listUpstreamCredentials"],
  users: ["listUsers"],
};
const ALL_READS = new Set(Object.values(READS).flat());

test("nothing is asked for a section before its tab is opened, and nothing again when it is opened again", async ({ page }) => {
  // It waits out two rounds of the project list's check.
  test.slow();
  await signIn(page);
  await expect(page.getByTestId("session-row").first()).toBeVisible();
  await requests(page);
  await openSettingsPage(page);
  const asked = async () => (await requests(page)).filter((name) => ALL_READS.has(name));
  // Long enough for a read that starts late, and for one round of the project list's 5 s check.
  await page.waitForTimeout(5_500);
  await tab(page, "appearance").click();
  await showsOnly(page, "appearance");
  await page.waitForTimeout(300);
  expect(await asked()).toEqual([]);
  const seen = new Set<string>();
  for (const id of ["coordinators", "tokens", "integrations", "users", "projects"] as const) {
    await tab(page, id).click();
    await showsOnly(page, id);
    const got = new Set<string>();
    const fresh = READS[id].filter((name) => name !== "listGithubTokens" || !seen.has(name));
    await expect.poll(async () => (await asked()).forEach((name) => got.add(name)) ?? fresh.filter((name) => !got.has(name))).toEqual([]);
    await page.waitForTimeout(300);
    for (const name of await asked()) got.add(name);
    expect([...got].filter((name) => !READS[id].includes(name))).toEqual([]);
    for (const name of got) seen.add(name);
  }
  // Left, the project list is not checked any more; opened again, it alone is read.
  await tab(page, "account").click();
  await showsOnly(page, "account");
  await requests(page);
  await page.waitForTimeout(5_500);
  expect(await asked()).toEqual([]);
  for (const id of ["tokens", "integrations", "users", "projects"] as const) {
    await tab(page, id).click();
    await showsOnly(page, id);
    await page.waitForTimeout(300);
    expect(await asked()).toEqual(id === "projects" ? ["listProjectRegistry"] : []);
  }
});

test("a tab shows an indicator while its data is held back, another shows meanwhile, and the data takes its place", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signIn(page);
  await expect(page.getByTestId("session-row").first()).toBeVisible();
  await openSettingsPage(page);
  await page.evaluate((names) => (globalThis as unknown as { __micoldMock: MockHooks }).__micoldMock.holdRequests(names), [...ALL_READS]);
  const waiting = (id: string) => panel(page, id).getByRole("progressbar");
  const reading = SECTIONS.filter((id) => READS[id].length > 0);
  for (const id of reading) {
    await tab(page, id).click();
    await showsOnly(page, id);
    await expect(waiting(id).first()).toBeVisible();
    await expect(waiting(id).first()).toHaveAccessibleName(/^Loading .+…$/);
    const { violations } = await new AxeBuilder({ page }).include('[data-testid="settings-page"]').withTags(["wcag2a", "wcag2aa"]).analyze();
    expect(violations.map((v) => `${id}: ${v.id} ${v.nodes.map((n) => n.target).join(" ")}`)).toEqual([]);
    await tab(page, "appearance").click();
    await showsOnly(page, "appearance");
    await expect(page.getByTestId("theme-choice")).toBeVisible();
  }
  await page.evaluate(() => (globalThis as unknown as { __micoldMock: MockHooks }).__micoldMock.releaseRequests());
  for (const id of reading) {
    await tab(page, id).click();
    await showsOnly(page, id);
    await expect(waiting(id)).toHaveCount(0);
  }
  await expect(page.getByTestId("user-row-u2")).toHaveCount(1);
});

test("every section is reached by keyboard alone, and arrows open nothing", async ({ page }) => {
  await signIn(page);
  await openSettingsPage(page);
  await page.getByTestId("settings-back").focus();
  await page.keyboard.press("Tab");
  expect(await focused(page)).toBe("settings-section-account");
  const outline = (id: string) => tab(page, id).evaluate((el) => getComputedStyle(el).outlineStyle);
  expect(await outline("account")).toBe("solid");
  for (const [key, at] of [["ArrowRight", "appearance"], ["ArrowLeft", "account"], ["ArrowLeft", "users"], ["ArrowRight", "account"], ["End", "users"], ["Home", "account"]] as const) {
    await page.keyboard.press(key);
    expect(await focused(page)).toBe(`settings-section-${at}`);
  }
  await showsOnly(page, "account");
  await expect(page.locator('[data-testid^="settings-panel-"]')).toHaveCount(1);
  // Enter and Space take turns.
  for (const [i, id] of SECTIONS.slice(1).entries()) {
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press(i % 2 ? "Space" : "Enter");
    await showsOnly(page, id);
    expect(await focused(page)).toBe(`settings-section-${id}`);
  }
  // The next Tab leaves the row for the panel, also from a tab that is not the selected one.
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("Tab");
  expect(await focused(page)).toBe("settings-panel-users");
  await page.keyboard.press("Shift+Tab");
  expect(await focused(page)).toBe("settings-section-users");
  // A tab pressed shows its line, not a ring.
  await tab(page, "tokens").click();
  await showsOnly(page, "tokens");
  expect(await outline("tokens")).toBe("none");
});

test("an operator at Users has no selected tab, a panel named Users, and Tab lands on the first tab", async ({ page }) => {
  await signIn(page);
  await openSettings(page, "users");
  await provisionMock(page, "setRole", "operator");
  await expect(tab(page, "users")).toHaveCount(0);
  await expect(page.getByRole("tab", { selected: true })).toHaveCount(0);
  await expect(page.getByRole("tabpanel", { name: "Users", exact: true })).toContainText("Only an owner can manage users.");
  await page.getByTestId("settings-back").focus();
  await page.keyboard.press("Tab");
  expect(await focused(page)).toBe("settings-section-account");
  await page.keyboard.press("Tab");
  expect(await focused(page)).toBe("settings-panel-users");
});

for (const width of [360, 1920]) {
  test(`at ${width} px the page never scrolls sideways and the selected tab is in view`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await signIn(page);
    await openSettingsPage(page);
    // The last tab first: at 360 px it starts out of view. Then back over the others.
    for (const id of [...SECTIONS].reverse()) {
      // A click from the page: Playwright would scroll the tab into view for a press.
      await tab(page, id).evaluate((el) => (el as HTMLElement).click());
      await showsOnly(page, id);
      await expect(tab(page, id)).toBeInViewport({ ratio: 1 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
    }
  });
}

test("Settings opened at the last tab on a phone has it in view", async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto("/settings?section=users");
  await page.getByRole("button", { name: /GitHub/ }).click();
  await showsOnly(page, "users");
  await expect(tab(page, "users")).toBeInViewport({ ratio: 1 });
});

for (const scheme of ["light", "dark"] as const) {
  for (const width of [360, 1280]) {
    test(`axe finds no fault on any tab, ${scheme} at ${width} px`, async ({ page }) => {
      // Seven scans of long pages: slow in Firefox on a CI runner (#3102).
      test.slow();
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await page.setViewportSize({ width, height: 900 });
      await signIn(page);
      await openSettingsPage(page);
      for (const id of SECTIONS) {
        await tab(page, id).click();
        await showsOnly(page, id);
        const { violations } = await new AxeBuilder({ page }).include('[data-testid="settings-page"]').withTags(["wcag2a", "wcag2aa"]).analyze();
        expect(violations.map((v) => `${id}: ${v.id} ${v.nodes.map((n) => n.target).join(" ")}`)).toEqual([]);
      }
    });
  }
}
