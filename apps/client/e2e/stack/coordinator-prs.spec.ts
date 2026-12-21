// #2778 M6 (T069; US11; FR-071, FR-079): a worker's pull request on the coordinator page against
// the real stack in process mode, with no GitHub: the worker's fake CLI runs `report_pr` from its
// first prompt. The child's chip shows the number, the repository and CI `unknown` (the runtime
// could not read GitHub), the page's PR list shows the same PR with why, and nothing on the page
// writes to GitHub: no button in the list, and no link while the record has no url. The poller's
// reads, events and ready to close run in the kind suite (`coordinator::prs`). Chromium, Firefox and
// WebKit (playwright.stack.config.ts).
import { join } from "node:path";
import { coordinator, signIn, worker } from "./coordinatorSteps";
import { expect, test } from "./fixtures";
import { startStack, type Stack } from "./stackProcess";

let stack: Stack;
test.describe.configure({ mode: "serial" });
test.beforeAll(async () => {
  stack = await startStack(undefined, {
    idp: true,
    pathFirst: join(__dirname, "fake-cli"),
  });
});
test.afterAll(async () => {
  await stack?.stop({ removeDir: true });
});

test("US11: a reported PR shows on its child and in the PR list, read only, CI unknown without GitHub", async ({
  page,
}) => {
  await signIn(page, true);
  const project = await coordinator(page, "pr-lead");
  await worker(page, project, "kid-pr", `@tool report_pr ${JSON.stringify({ number: 12 })}`);

  // US11 s1: the child row shows #12 with its repository and state; CI unknown, no GitHub here.
  const chip = page.getByTestId("children-list").locator('[data-testid^="child-pr-"]').first();
  await expect(chip).toContainText("#12", { timeout: 30_000 });
  await expect(chip).toContainText(`${project}/`);
  await expect(chip).toContainText("CI unknown", { timeout: 60_000 });

  // FR-071: the PR list names it once, with why CI is unknown.
  const list = page.getByTestId("coordinator-prs");
  const ids = () => list.locator('[data-testid^="pr-"]:not([data-testid$="-container"])').evaluateAll((rows) => [...new Set(rows.map((r) => r.getAttribute("data-testid")))]);
  await expect.poll(ids).toHaveLength(1);
  await expect(list).toContainText("#12");
  await expect(list).toContainText("CI unknown:");

  // FR-079: read only; no link without a url, no control that writes.
  await expect(list.getByRole("button")).toHaveCount(0);
  await expect(chip).not.toHaveAttribute("role", "link");
  await expect(page.getByRole("link", { name: /open on GitHub/ })).toHaveCount(0);
});
