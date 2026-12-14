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

/** Waits until the page has handled the last input: two frames painted, so its handlers and any request they start have run. */
async function settle(page: Page) {
  await page.evaluate(() => new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done()))));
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
  await settle(page);
  expect(pages).toBe(0);
});

test("an image in a message is never requested", async ({ page }) => {
  const requested: string[] = [];
  page.on("request", (request) => {
    if (new URL(request.url()).hostname === "e.x") requested.push(request.url());
  });
  await sendEcho(page, "look ![a chart](https://e.x/i.png)");
  await expect(page.getByTestId("transcript-scroll").getByLabel("Image source: a chart").first()).toBeVisible();
  await settle(page);
  expect(requested).toEqual([]);
});

// 2377 T028 (FR-012): a code block's copy action reports what happened, on every engine.
const CODE = "```ts\nconst answer = 42;\n```";
const lastCopy = (page: Page) => page.getByTestId("transcript-scroll").getByTestId("md-code-copy").last();
const lastFeedback = (page: Page) => page.getByTestId("transcript-scroll").getByTestId("md-code-feedback").last();

test("copying a code block says Copied. when the browser grants the clipboard", async ({ page, context, browserName }) => {
  test.skip(browserName !== "chromium", "only Chromium takes a clipboard-write permission grant");
  await context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await sendEcho(page, CODE);
  await lastCopy(page).click();
  await expect(lastFeedback(page)).toHaveText("Copied.");
});

test("copying a code block says so when the browser refuses the clipboard", async ({ page }) => {
  // Refuse both ways `copyText` tries, as an insecure origin with no fallback would.
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", { value: { writeText: () => Promise.reject(new Error("denied")) }, configurable: true });
    document.execCommand = () => false;
  });
  await sendEcho(page, CODE);
  await lastCopy(page).click();
  await expect(lastFeedback(page)).toHaveText(/Select the text and copy it yourself/);
});

// With no grant and no stub the outcome depends on the engine's clipboard policy, so either is right
// here; the two cases above pin each outcome down where the engine allows it.
test("copying a code block shows some feedback on every engine", async ({ page }) => {
  await sendEcho(page, CODE);
  await expect(lastCopy(page)).toBeVisible();
  await lastCopy(page).click();
  await expect(lastFeedback(page)).toHaveText(/Copied\.|Select the text and copy it yourself/);
});

// 2377 T046 (US3 scenarios 1 and 4, FR-007): the last-chunk state of a stream through the real path.
// The mock agent echoes whole messages, so a prompt that ends mid-fence or mid-link stands in for it.
test("a message ending inside an open fence shows a code block and no fence characters", async ({ page }) => {
  // The fence opens on a line of its own, so it still does after the echo's "Echo: " prefix.
  await sendEcho(page, "Open\n```ts\nconst a = 1\n");
  const scroll = page.getByTestId("transcript-scroll");
  const echo = scroll.getByRole("group", { name: "Assistant" }).last();
  await expect(echo.getByTestId("md-code-block")).toHaveText("const a = 1");
  await expect(scroll).not.toContainText("```");
});

test("a message ending inside a link shows it as written, with no link", async ({ page }) => {
  await sendEcho(page, "read [text](http://ex");
  const scroll = page.getByTestId("transcript-scroll");
  await expect(scroll.getByText("read [text](http://ex").last()).toBeVisible();
  await expect(scroll.getByTestId("md-link")).toHaveCount(0);
});
