// #1742 T018, T036 (US2.6, FR-018): a request over the session's request limit is answered `rate_limited`;
// the client words it itself and shows it in the existing error banner, never the server's message.
// Mock build, in chromium, firefox and webkit.
import { expect, test } from "@playwright/test";
import { signIn } from "./helpers";

test("a rate_limited refusal shows the rate-limit copy in the error banner", async ({ page }) => {
  await signIn(page);
  await page.evaluate(() => (globalThis as unknown as { __micoldMock: { rateLimitNext(): void } }).__micoldMock.rateLimitNext());
  await page.getByTestId("add-project-action").click();
  const dialog = page.getByTestId("add-project-dialog");
  await dialog.getByRole("textbox").fill("https://github.com/acme-org/other");
  await dialog.getByRole("button", { name: "Add", exact: true }).click();
  await expect(page.getByText("Too many requests from this tab. Wait a moment and try again.")).toBeVisible();
});

test("a 4429 close shows the same rate-limit copy in the connection banner", async ({ page }) => {
  await signIn(page);
  await page.evaluate(() => (globalThis as unknown as { __micoldMock: { dropConnectionRateLimited(): void } }).__micoldMock.dropConnectionRateLimited());
  await expect(page.getByTestId("connection-banner").getByText("Too many requests from this tab. Wait a moment and try again.")).toBeVisible();
});
