// 2174 T009 (US1; FR-001, FR-003, SC-001, SC-006): the triage Overview in three browsers. Tab reaches
// every card and session line with a visible focus ring, Enter and Space open what they show, and
// "Need you: N" agrees with the needs-you group and opens its first session.
import { expect, test, type Page } from "@playwright/test";
import { signIn } from "./helpers";

const active = (page: Page) =>
  page.evaluate(() => {
    const el = document.activeElement as HTMLElement | null;
    const s = el ? getComputedStyle(el) : null;
    return { id: el?.getAttribute("data-testid") ?? "", label: el?.getAttribute("aria-label") ?? "", ring: !!s && (s.outlineStyle !== "none" || s.boxShadow !== "none") };
  });

test("Tab reaches every card and session line with a visible focus ring", async ({ page, browserName }) => {
  const tab = browserName === "webkit" && process.platform === "darwin" ? "Alt+Tab" : "Tab";
  await signIn(page);
  const cards = await page.getByTestId("overview-card-open").count();
  const lines = await page.getByTestId("overview-session").count();
  expect(cards).toBe(30);
  expect(lines).toBe(64);
  // A card with parallel runs has its count badge in the tab order too (#1956 FR-007).
  const counts = await page.getByTestId("card-runs").count();
  expect(counts).toBeGreaterThan(0);
  const stops = cards + counts + lines;
  await page.getByTestId("overview-card-open").first().focus();
  const seen = new Set<string>();
  let card = "";
  for (let i = 0; i < stops; i += 1) {
    const now = await active(page);
    expect(now.id).toMatch(/^(overview-(card-open|session)|card-runs)$/);
    expect(now.ring).toBe(true);
    // Two counts can read the same: a count is told apart by the card it sits on.
    if (now.id === "overview-card-open") card = now.label;
    seen.add(now.id === "card-runs" ? `${now.id}:${card}` : `${now.id}:${now.label}`);
    await page.keyboard.press(tab);
  }
  expect(seen.size).toBe(stops);
});

test("Enter on a session line opens the session, Space on a card opens its Changes", async ({ page }) => {
  await signIn(page);
  await page.getByTestId("overview-session").first().focus();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/\?session=/);
  await expect(page.getByTestId("session-title")).toBeVisible();
  await page.goBack();
  await page.getByTestId("overview-card-open").first().focus();
  await page.keyboard.press("Space");
  await expect(page.getByTestId("changes-header")).toBeVisible();
});

test("Need you: N equals the needs-you group and opens its first session", async ({ page }) => {
  await signIn(page);
  const jump = page.getByTestId("need-you-jump");
  const counts = page.getByTestId("session-filter-needs-you");
  await expect(counts).toHaveText(/^Needs you \d+$/);
  const n = Number(/(\d+)$/.exec((await counts.textContent()) ?? "")?.[1]);
  expect(n).toBeGreaterThan(0);
  await expect(jump).toHaveText(`Need you: ${n}`);
  const first = page.getByTestId("overview-card").first().getByTestId("overview-session").first();
  const label = (await first.getAttribute("aria-label")) ?? "";
  await jump.click();
  await expect(page).toHaveURL(/\?session=/);
  await expect(page.getByTestId("session-title")).toHaveText(label.replace(/^Open /, "").replace(/, [^,]+$/, ""));
});

// #2381 M5.8 (T064): the card grid on theme A, with its daemons online and offline.
for (const [state, query] of [["online", ""], ["offline", "?mock-daemons=offline"]] as const) {
  test(`cards are outlined surfaces in one grid, daemons ${state}`, async ({ page }) => {
    if (query) {
      await page.goto(`/sessions${query}`);
      await page.getByRole("button", { name: /GitHub/ }).click();
    } else await signIn(page);
    const card = page.getByTestId("overview-card").first();
    await expect(card).toBeVisible();
    const surface = await card.evaluate((el) => {
      const s = getComputedStyle(el.firstElementChild as Element);
      return { border: s.borderTopWidth, radius: s.borderTopLeftRadius, height: (el.firstElementChild as HTMLElement).offsetHeight - (el as HTMLElement).offsetHeight };
    });
    // The surface fills its grid cell, so cards of a row are equally tall.
    expect(surface).toEqual({ border: "1px", radius: "10px", height: 0 });
    if (query) await expect(page.getByTestId("card-stale").first()).toBeVisible();
  });
}
