// TEMPORARY (#3045): measurement only, removed before the pull request.
import { expect, test, type Page } from "@playwright/test";
import { signIn } from "./helpers";

// Time from pushing a session state change until the first session row shows it.
const sample = (page: Page, state: string, label: string) =>
  page.evaluate(
    ([state, label]) =>
      new Promise<number>((resolve) => {
        const row = document.querySelector('[data-testid="session-row"]')!;
        const start = performance.now();
        new MutationObserver((_, obs) => {
          if (row.getAttribute("aria-label") !== label) return;
          obs.disconnect();
          resolve(performance.now() - start);
        }).observe(row, { attributes: true, subtree: true, childList: true });
        (globalThis as unknown as { __micoldMock: { pushChange(c: unknown): void } }).__micoldMock.pushChange({ kind: "session-state", sessionId: "d1-p1-l1-s1", state });
      }),
    [state, label],
  );

test("measure", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium");
  await signIn(page);
  const ms: number[] = [];
  for (let i = 0; i < 10; i += 1) ms.push(Math.round(await sample(page, i % 2 ? "working" : "error", i % 2 ? "session 1, Working" : "session 1, Error")));
  console.log("SAMPLES", JSON.stringify(ms));
  expect(ms.length).toBe(10);
});
