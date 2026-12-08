// The local sign-in as a person does it (#2270): open the web URL `scripts/local-stack.sh` printed, not
// one the fixtures mint. The plain Playwright page is used on purpose: `./fixtures` adds a link of its
// own to every `goto`, which hid that the stack printed none. The first test opens the printed URL and
// reaches the sidebar; the others open the bare address, and the used link, and read the guidance.
import { expect, test } from "@playwright/test";
import { startStack, STACK_WEB_PORT, type Stack } from "./stackProcess";

let stack: Stack;
test.describe.configure({ mode: "serial" });
test.beforeAll(async () => {
  stack = await startStack();
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
});

test("the bare web address says there is no sign-in link and how to get one, not that it was refused", async ({ page }) => {
  await page.goto(`http://127.0.0.1:${STACK_WEB_PORT}/`);
  await page.getByRole("button", { name: "Sign in with Local orchestrator" }).click();
  await expect(page.getByRole("alert").filter({ hasText: "No sign-in link" })).toContainText("mise run local-stack-link");
  await expect(page.getByText(/refused the sign-in/)).toHaveCount(0);
});

test("the URL the stack printed signs in and reaches the sidebar", async ({ page }) => {
  const url = stack.printedWebUrl();
  expect(new URL(url).searchParams.get("link"), `the stack printed no sign-in link:\n${stack.output()}`).toBeTruthy();
  await page.goto(url);
  await page.getByRole("button", { name: "Sign in with Local orchestrator" }).click();
  await expect(page.getByTestId("sidebar")).toBeVisible();
  expect(page.url()).not.toContain("link=");
});

test("opening the printed link a second time says it was used and how to get a new one", async ({ page }) => {
  await page.goto(stack.printedWebUrl());
  await page.getByRole("button", { name: "Sign in with Local orchestrator" }).click();
  await expect(page.getByRole("alert").filter({ hasText: "already used or has expired" })).toContainText("mise run local-stack-link");
});
