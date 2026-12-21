// Steps the coordinator stack specs share (#2778 M4, M5): sign in as the owner, create and start a
// coordinator, talk to its fake CLI, start a worker through the real tools.
import { type Page } from "@playwright/test";
import { asIdentity, expect, invite } from "./fixtures";
import { STACK_WEB_PORT } from "./stackProcess";

export const WEB = `http://127.0.0.1:${STACK_WEB_PORT}`;
export const OWNER = {
  id: 7811,
  login: "rook",
  sub: "g-rook",
  email: "rook@example.test",
};

export async function signIn(page: Page, first: boolean): Promise<void> {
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
export async function say(page: Page, text: string, outcome: string): Promise<string> {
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
export async function coordinator(page: Page, name: string): Promise<string> {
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
export async function worker(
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

