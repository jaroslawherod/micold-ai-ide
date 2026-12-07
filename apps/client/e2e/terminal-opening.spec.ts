// #2232 US2 (FR-003, SC-002): keys typed into a terminal that is still opening are delivered in order
// once it opens, or a visible note says they were not sent; a failed open shows both the failure and
// the note. The mock holds each opening terminal until released (`holdTerminalOpen`).
import { expect, test, type Page } from "@playwright/test";
import { signIn } from "./helpers";

type Mock = { holdTerminalOpen(): void; releaseTerminalOpen(outcome: "open" | "refused"): void };
const mock = <T,>(page: Page, run: (m: Mock) => T) => page.evaluate(`(${run.toString()})(globalThis.__micoldMock)`);
// The mock's second session of a location is a terminal session (fixture.ts); the first is not.
const show = (page: Page, nth: number) => page.getByTestId("session-row").nth(nth).click();

test("keys typed while a returning terminal opens are delivered in order once it opens", async ({ page }) => {
  await signIn(page);
  await show(page, 1);
  await expect(page.locator(".xterm:visible")).toBeVisible();
  await show(page, 0);
  await mock(page, (m) => m.holdTerminalOpen());
  await show(page, 1);
  await page.locator(".xterm:visible").click();
  await page.keyboard.type("held keys 123");
  // Held, not yet sent: nothing echoed and no note.
  await expect(page.locator(".xterm:visible .xterm-rows")).not.toContainText("held keys");
  await expect(page.getByTestId("terminal-input-unsent")).toHaveCount(0);
  await mock(page, (m) => m.releaseTerminalOpen("open"));
  await expect(page.locator(".xterm:visible .xterm-rows")).toContainText("held keys 123");
  await expect(page.getByTestId("terminal-input-unsent")).toHaveCount(0);
});

test("a terminal that fails to open shows the failure and that the typed input was not sent", async ({ page }) => {
  await signIn(page);
  await mock(page, (m) => m.holdTerminalOpen());
  await show(page, 1);
  await page.locator(".xterm:visible").click();
  await page.keyboard.type("lost");
  await mock(page, (m) => m.releaseTerminalOpen("refused"));
  await expect(page.getByTestId("terminal-input-unsent")).toHaveText("Input typed while the terminal was opening was not sent.");
  await expect(page.getByTestId("terminal-placeholder")).toBeVisible();
  await expect(page.locator(".xterm:visible .xterm-rows")).not.toContainText("lost");
  // The refused terminal takes no more input: typing says it is not sent, and nothing is held.
  await page.keyboard.type("more");
  await expect(page.getByTestId("terminal-input-refused")).toBeVisible();
});
