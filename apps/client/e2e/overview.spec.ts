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
  await page.getByTestId("overview-card-open").first().focus();
  const seen = new Set<string>();
  for (let i = 0; i < cards + lines; i += 1) {
    const now = await active(page);
    expect(now.id).toMatch(/^overview-(card-open|session)$/);
    expect(now.ring).toBe(true);
    seen.add(`${now.id}:${now.label}`);
    await page.keyboard.press(tab);
  }
  expect(seen.size).toBe(cards + lines);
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
  const counts = page.getByTestId("triage-counts");
  const n = Number(/Needs you: (\d+)/.exec((await counts.textContent()) ?? "")?.[1]);
  expect(n).toBeGreaterThan(0);
  await expect(jump).toHaveText(`Need you: ${n}`);
  const first = page.getByTestId("overview-card").first().getByTestId("overview-session").first();
  const label = (await first.getAttribute("aria-label")) ?? "";
  await jump.click();
  await expect(page).toHaveURL(/\?session=/);
  await expect(page.getByTestId("session-title")).toHaveText(label.replace(/^Open /, "").replace(/, [^,]+$/, ""));
});
