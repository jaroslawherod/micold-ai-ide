// #2778 M4 (T045, T046; US3, US4, US6, US9; FR-020..FR-024, FR-032, FR-033, FR-044): a coordinator's
// children and its "Needs you" inbox against the real stack. The coordinator's fake CLI starts two
// workers through the real tools; one worker asks (its own fake CLI runs `ask_coordinator` from its
// first prompt), the coordinator escalates, and the user answers on the page: the child goes
// `waiting on you` and back, the badge, status bar and Overview count the question, and a second
// window of the same user sees the badge clear. Chromium, Firefox and WebKit
// (playwright.stack.config.ts).
import { join } from "node:path";
import { type Browser, type Page } from "@playwright/test";
import { asIdentity, expect, invite, test } from "./fixtures";
import { STACK_WEB_PORT, startStack, type Stack } from "./stackProcess";

const WEB = `http://127.0.0.1:${STACK_WEB_PORT}`;
const OWNER = {
  id: 7811,
  login: "rook",
  sub: "g-rook",
  email: "rook@example.test",
};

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

async function signIn(page: Page, first: boolean): Promise<void> {
  await asIdentity(OWNER);
  await page.goto(`${WEB}/`);
  await expect(page).toHaveURL(/\/sign-in/);
  if (first)
    await page.goto(
      `${page.url()}${page.url().includes("?") ? "&" : "?"}invite=${encodeURIComponent(await invite("owner"))}`,
    );
  await page.getByRole("button", { name: "Sign in with GitHub" }).click();
  await expect(page.getByTestId("sidebar-coordinators")).toBeVisible({
    timeout: 60_000,
  });
}

/** Say `text` to the running coordinator and wait for one more `outcome` in its transcript. */
async function say(page: Page, text: string, outcome: string): Promise<string> {
  const view = page
    .getByTestId("coordinator-chat")
    .getByTestId("transcript-view");
  const count = async () =>
    (await view.innerText().catch(() => "")).split(outcome).length - 1;
  const before = await count();
  await page.getByLabel("Prompt", { exact: true }).fill(text);
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await expect.poll(count, { timeout: 60_000 }).toBeGreaterThan(before);
  return view.innerText();
}

/** Create and start coordinator `name` on the first project; its project label. */
async function coordinator(page: Page, name: string): Promise<string> {
  await page.getByTestId("new-coordinator-action").click();
  const dialog = page.getByTestId("new-coordinator-dialog");
  const boxes = dialog
    .getByTestId("new-coordinator-projects")
    .getByRole("checkbox");
  await expect(boxes.first()).toBeVisible({ timeout: 30_000 });
  await dialog.getByLabel("Name", { exact: true }).fill(name);
  await boxes.first().click();
  await dialog.getByTestId("new-coordinator-submit").click();
  await expect(page.getByTestId("coordinator-page")).toBeVisible();
  const project = (
    await page.getByTestId("coordinator-projects").innerText()
  ).trim();
  await page.getByRole("button", { name: "Start", exact: true }).click();
  await expect(page.getByTestId("coordinator-state")).toHaveText(
    "State: running",
    { timeout: 90_000 },
  );
  await expect(page.getByTestId("children-empty")).toBeVisible();
  return project;
}

/** Start a worker in `project` on branch `branch` whose first prompt is `prompt`. */
async function worker(
  page: Page,
  project: string,
  branch: string,
  prompt: string,
): Promise<void> {
  await say(
    page,
    `@tool create_worktree ${JSON.stringify({ project, branch })}`,
    "tool create_worktree =>",
  );
  await say(
    page,
    `@tool create_session ${JSON.stringify({ ref: `${project} / ${branch}`, prompt })}`,
    "tool create_session =>",
  );
}

test("US3, US4, US9: children with live states, an escalated question answered from the page, the shell tells the user", async ({
  page,
  browser,
}) => {
  await signIn(page, true);
  const project = await coordinator(page, "lead");

  // US3 s1: two children, each a row within 5 s of its creation, with no timer of the client.
  await worker(page, project, "kid-one", "hello");
  const ask = {
    subject: "Which base?",
    body: "main or next",
    options: ["main", "next"],
    request_id: "rq-e2e-1",
  };
  await worker(
    page,
    project,
    "kid-two",
    `@tool ask_coordinator ${JSON.stringify(ask)}`,
  );
  const rows = page
    .getByTestId("children-list")
    .locator('[data-testid^="child-row-"]');
  await expect(rows).toHaveCount(2, { timeout: 5_000 });
  await expect(page.getByTestId("children-list")).toContainText("working");
  // US3 s8: one project chip with its repository count.
  await expect(
    rows.first().locator('[data-testid^="child-project-"]').first(),
  ).toContainText("1 repository");

  // US4 s1, US9 s1: the coordinator escalates; the child waits on the user, the shell counts it.
  await say(
    page,
    `@tool escalate_question ${JSON.stringify({ request_id: ask.request_id })}`,
    "tool escalate_question",
  );
  await expect(page.getByTestId("children-list")).toContainText(
    "waiting on you",
    { timeout: 5_000 },
  );
  await expect(page.getByTestId(`question-${ask.request_id}`)).toBeVisible();

  // US9 s1, US6 s2: a window on the shell (the page is full screen) shows the badge, the status
  // bar's count and the Overview's group.
  const other = await secondWindow(browser);
  await expect(other.getByTestId("coordinator-row-badge-lead")).toHaveText(
    "1",
    { timeout: 30_000 },
  );
  await expect(other.getByTestId("status-bar-questions")).toHaveText(
    "Questions: 1",
  );
  await expect(other.getByTestId("triage-group-questions")).toContainText(
    "lead: Which base?",
  );

  // US4 s2: the user answers by option; it shows answered, the child works again, both badges clear.
  const card = page.getByTestId(`question-${ask.request_id}`);
  await expect(card).toContainText(ask.request_id);
  await card.getByRole("button", { name: "Answer main" }).click();
  await expect(
    page.getByTestId(`question-answered-${ask.request_id}`),
  ).toContainText("main");
  await expect(other.getByTestId("coordinator-row-badge-lead")).toHaveCount(0, {
    timeout: 30_000,
  });

  // The answer reaches the asking worker by its request id: its transcript shows the pointer.
  await page
    .getByTestId("children-list")
    .getByRole("link", { name: /working/ })
    .first()
    .click();
  await expect(page.getByTestId("child-transcript")).toContainText(
    ask.request_id,
    { timeout: 60_000 },
  );
  await page.getByTestId("child-back").click();

  await other.context().close();
});

test("US6: two coordinators keep their children and questions apart", async ({
  page,
}) => {
  await signIn(page, false);
  await coordinator(page, "second");
  await expect(page.getByTestId("children-empty")).toBeVisible();
  await expect(page.getByTestId("needs-you-empty")).toBeVisible();
  await expect(page.getByTestId("coordinator-row-badge-second")).toHaveCount(0);
});

/** The session id that the last `create_session` result in `transcript` names. */
function lastSession(transcript: string): string {
  const results = transcript.split("tool create_session =>");
  const id = /"?session(?:_id)?"?\s*[:=]\s*"?([A-Za-z0-9_-]{6,})/.exec(
    results[results.length - 1] ?? "",
  )?.[1];
  if (!id) throw new Error(`no session id in: ${results[results.length - 1]}`);
  return id;
}

test("US3, US4: a PR chip, close_unit's done row, a permission prompt, the coordinator answering first", async ({
  page,
}) => {
  await signIn(page, false);
  const project = await coordinator(page, "third");
  const list = page.getByTestId("children-list");

  // US3 s5: report_done with a PR reads ready for review with the PR's repository label; close_unit
  // makes the row done (FR-026), greyed under the finished toggle.
  const done = { outcome: "succeeded", body: "shipped", prs: [{ number: 41 }] };
  await worker(
    page,
    project,
    "kid-pr",
    `@tool report_done ${JSON.stringify(done)}`,
  );
  const transcript = await page
    .getByTestId("coordinator-chat")
    .getByTestId("transcript-view")
    .innerText();
  const prSession = lastSession(transcript);
  await expect(list).toContainText("ready for review", { timeout: 30_000 });
  const chip = list.locator('[data-testid^="child-pr-"]').first();
  await expect(chip).toContainText(`${project}/`);
  await expect(chip).toContainText("#41");
  await say(
    page,
    `@tool close_unit ${JSON.stringify({ session: prSession })}`,
    "tool close_unit",
  );
  const toggle = page.getByTestId("children-finished-toggle");
  await expect(toggle).toBeVisible({ timeout: 5_000 });
  await toggle.click();
  await expect(list).toContainText("done");

  // US4 s3: the coordinator answers first; the card shows its answer and offers the user none.
  const first = { subject: "Tabs?", body: "", request_id: "rq-first" };
  await worker(
    page,
    project,
    "kid-first",
    `@tool ask_coordinator ${JSON.stringify(first)}`,
  );
  await say(
    page,
    `@tool escalate_question ${JSON.stringify({ request_id: first.request_id })}`,
    "tool escalate_question",
  );
  await expect(page.getByTestId(`question-${first.request_id}`)).toBeVisible({
    timeout: 30_000,
  });
  await say(
    page,
    `@tool answer_question ${JSON.stringify({ request_id: first.request_id, text: "spaces" })}`,
    "tool answer_question",
  );
  await expect(
    page.getByTestId(`question-answered-${first.request_id}`),
  ).toContainText("Answered by the coordinator: spaces", { timeout: 30_000 });
  await expect(
    page.getByTestId(`question-${first.request_id}`).getByLabel("Your answer"),
  ).toHaveCount(0);

  // FR-025: a child whose session shows a permission prompt waits on the user.
  await worker(page, project, "kid-perm", "permission please");
  await expect(list).toContainText("waiting on you", { timeout: 30_000 });
});

async function secondWindow(browser: Browser): Promise<Page> {
  const context = await browser.newContext();
  const page = await context.newPage();
  await signIn(page, false);
  return page;
}
