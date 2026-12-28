// 2377 T019 (US2 scenarios 2-4, FR-005, FR-006): in the real browser a safe link opens a new page with
// no opener, a `javascript:` link runs nothing, and an image in a message is never requested. The
// mock agent echoes the prompt, so the prompt is the markdown under test.
import { expect, test, type Page } from "@playwright/test";
import { openSeeded, signIn } from "./helpers";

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

// 3069 US4, SC-201: tables, code and tool cards take the pane's width; prose keeps a readable line.
const PROSE = "word ".repeat(60).trim();
const WIDE_MESSAGE = `start\n\n${PROSE}\n\n- ${PROSE}\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n\`\`\`\n${"x".repeat(600)}\n\`\`\``;

async function wideReply(page: Page, text: string) {
  await page.setViewportSize({ width: 1920, height: 1000 });
  await openSeeded(page, "seedToolRun");
  await page.getByLabel("Prompt", { exact: true }).fill(text);
  await page.getByRole("button", { name: "Send", exact: true }).click();
  return page.getByTestId("transcript-scroll").getByRole("group", { name: "Assistant" }).filter({ hasText: "Echo:" }).last();
}

test("at 1920 px a table, a code block and a tool card are as wide as the content, prose at most 720 px", async ({ page }) => {
  const reply = await wideReply(page, WIDE_MESSAGE);
  await expect(reply.getByTestId("md-table")).toBeVisible();
  const box = async (l: ReturnType<Page["getByTestId"]>) => (await l.boundingBox())!;
  const group = await box(reply);
  const table = await box(reply.getByTestId("md-table"));
  const right = group.x + group.width;
  expect(group.width).toBeGreaterThan(1000);
  expect(Math.abs(table.x + table.width - right)).toBeLessThanOrEqual(1);
  const code = await box(reply.getByTestId("md-code"));
  expect(Math.abs(code.x - table.x)).toBeLessThanOrEqual(1);
  expect(Math.abs(code.x + code.width - right)).toBeLessThanOrEqual(1);
  const card = await box(page.getByTestId("transcript-scroll").getByRole("button", { name: /^Bash, / }).first());
  expect(Math.abs(card.x - table.x)).toBeLessThanOrEqual(2);
  expect(Math.abs(card.x + card.width - right)).toBeLessThanOrEqual(2);
  const prose = await reply.getByTestId("md-prose").all();
  expect(prose.length).toBeGreaterThanOrEqual(3);
  for (const block of prose) {
    const at = await box(block);
    expect(at.width).toBeLessThanOrEqual(720);
    expect(Math.abs(at.x - table.x)).toBeLessThanOrEqual(1);
  }
  expect(await reply.getByTestId("md-code-surface").evaluate((n) => n.scrollWidth - n.clientWidth)).toBeGreaterThan(0);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
});

test("a table wider than the pane scrolls inside its own block", async ({ page }) => {
  const head = Array.from({ length: 40 }, (_, i) => `column ${i}`).join(" | ");
  const reply = await wideReply(page, `start\n\n| ${head} |\n|${"---|".repeat(40)}\n| ${"x | ".repeat(40)}`);
  const table = reply.getByTestId("md-table");
  await expect(table).toBeVisible();
  expect(await table.evaluate((n) => {
    let p = n.parentElement!;
    while (p.parentElement && getComputedStyle(p).overflowX !== "auto" && getComputedStyle(p).overflowX !== "scroll") p = p.parentElement;
    return p.scrollWidth - p.clientWidth;
  })).toBeGreaterThan(0);
  expect((await table.boundingBox())!.width).toBeGreaterThan((await reply.boundingBox())!.width);
  expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
});
