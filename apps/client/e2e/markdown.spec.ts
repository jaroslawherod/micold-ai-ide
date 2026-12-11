// 2377 T019 (US2 scenarios 2-4, FR-005, FR-006): in the real browser a safe link opens a new page with
// no opener, a `javascript:` link runs nothing, and an image in a message is never requested. The
// mock agent echoes the prompt, so the prompt is the markdown under test.
import { expect, test, type Page } from "@playwright/test";
import { signIn } from "./helpers";

async function sendEcho(page: Page, text: string) {
  await signIn(page);
  await page.getByTestId("session-row").first().click();
  await page.getByLabel("Prompt", { exact: true }).fill(text);
  await page.getByRole("button", { name: "Send", exact: true }).click();
}

test("a safe link opens a new page without an opener", async ({ page, context }) => {
  await context.route("https://e.x/**", (route) => route.fulfill({ status: 200, contentType: "text/html", body: "<title>x</title>" }));
  await sendEcho(page, "see [the docs](https://e.x/docs)");
  const link = page.getByTestId("transcript-scroll").getByTestId("md-link").first();
  await expect(link).toBeVisible();
  const [opened] = await Promise.all([context.waitForEvent("page"), link.click()]);
  await opened.waitForLoadState();
  expect(await opened.evaluate(() => window.opener)).toBeNull();
});

test("a javascript: link opens nothing and runs nothing", async ({ page, context }) => {
  page.on("dialog", (dialog) => {
    throw new Error(`a dialog ran: ${dialog.message()}`);
  });
  let pages = 0;
  context.on("page", () => (pages += 1));
  await sendEcho(page, "do not [click me](javascript:alert(1))");
  const scroll = page.getByTestId("transcript-scroll");
  await expect(scroll.getByTestId("md-link")).toHaveCount(0);
  await scroll.getByText("click me").last().click();
  await page.waitForTimeout(300);
  expect(pages).toBe(0);
});

test("an image in a message is never requested", async ({ page }) => {
  const requested: string[] = [];
  page.on("request", (request) => {
    if (new URL(request.url()).hostname === "e.x") requested.push(request.url());
  });
  await sendEcho(page, "look ![a chart](https://e.x/i.png)");
  await expect(page.getByTestId("transcript-scroll").getByLabel("Image source: a chart").first()).toBeVisible();
  await page.waitForTimeout(300);
  expect(requested).toEqual([]);
});
