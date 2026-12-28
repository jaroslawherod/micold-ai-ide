// #3074 T023 (FR-015, contracts/ui.md): what the client says on a fresh install while no daemon is online, in
// every place that needs one, how it changes by itself, and that an error is announced once.
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { openAllSessions, openSettings, pushChange, signInToDesk } from "./helpers";

type State = "waiting" | "failed" | "none";
const TITLE: Record<State, string> = { waiting: "Waiting for Micold's workspace", failed: "Micold could not start its workspace", none: "No daemon is connected" };
const TEXT: Record<State, string> = {
  waiting: "This page becomes usable by itself when it is connected.",
  failed: "Micold could not start its workspace: the image registry.example/daemon:1 cannot be pulled. It is tried again by itself.",
  none: "The person who runs this install connects one.",
};
const ID = "prov-mock1";
const row = (over: Record<string, unknown>) => ({ kind: "upsert", entity: { type: "provisioned", value: { id: ID, name: "daemon-mock", kind: "kubernetes", desired: "running", ...over } } });
const link = (page: Page) => pushChange(page, { kind: "upsert", entity: { type: "daemon", value: { id: ID, name: "daemon-mock", status: "online" } } });
const notice = (page: Page, state: State) => page.getByTestId(`no-daemon-${state}`);

for (const state of ["waiting", "failed", "none"] as const) {
  test(`${state}: every place without a daemon says so`, async ({ page }) => {
    await signInToDesk(page, `/?mock-daemons=${state}`);
    const desk = page.getByTestId("desk").getByTestId(`no-daemon-${state}`);
    await expect(desk).toContainText(TEXT[state]);
    await expect(page.getByRole("alert")).toHaveCount(state === "failed" ? 1 : 0);
    await page.keyboard.press("Alt+KeyN");
    await expect(page.getByTestId("no-daemon-toast")).toContainText(TITLE[state]);
    await expect(page.getByTestId("new-session-dialog")).toHaveCount(0);

    await openAllSessions(page);
    await expect(page.getByTestId("overview-pane").getByTestId(`no-daemon-${state}`)).toContainText(TEXT[state]);
    await expect(page.getByText("No worktrees to show.")).toHaveCount(0);
    await expect(page.getByTestId("sidebar-no-daemon")).toHaveText(TITLE[state]);
    await expect(page.getByRole("alert")).toHaveCount(state === "failed" ? 1 : 0);
    await page.getByTestId("new-session-fab-slot").hover();
    await expect(page.getByTestId("tooltip")).toHaveText(`New session — ${TITLE[state]}`);

    await page.getByTestId("add-project-action").click();
    const dialog = page.getByTestId("add-project-dialog");
    await expect(dialog.getByTestId(`no-daemon-${state}`)).toContainText(TEXT[state]);
    await expect(dialog.getByRole("textbox")).toHaveCount(0);
    await expect(dialog.getByRole("button", { name: "Add", exact: true })).toBeDisabled();
    await dialog.getByRole("button", { name: "Cancel" }).click();
    await expect(dialog).toHaveCount(0);

    await openSettings(page, "integrations");
    await expect(page.getByTestId("settings-body-integrations").getByTestId(`no-daemon-${state}`)).toContainText(TEXT[state]);
  });
}

test("it changes without a reload: preparing, failed, tried again, connected", async ({ page }) => {
  await signInToDesk(page, "/?mock-daemons=waiting");
  await expect(notice(page, "waiting")).toBeVisible();
  const failure = { step: "await_pod", cause: "internal", reason: "no room on any node.", elapsed_ms: 1 };
  await pushChange(page, row({ state: "failed", failure }));
  await expect(page.getByRole("alert")).toContainText("no room on any node. It is tried again by itself.");
  // The cause stays while the next try runs.
  await pushChange(page, row({ state: "starting", failure }));
  await expect(page.getByRole("alert")).toContainText("no room on any node. It is tried again by itself.");
  await pushChange(page, row({ state: "running" }));
  await expect(notice(page, "waiting")).toBeVisible();
  await link(page);
  await expect(page.locator('[data-testid^="no-daemon-"]')).toHaveCount(0);
});

test("New session with a daemon and no project says that a project is needed", async ({ page }) => {
  await signInToDesk(page, "/?mock-daemons=waiting");
  await expect(notice(page, "waiting")).toBeVisible();
  await link(page);
  await page.keyboard.press("Alt+KeyN");
  const dialog = page.getByTestId("new-session-dialog");
  await expect(dialog).toContainText("Add a project first.");
  await expect(dialog.getByTestId("new-session-next")).toBeDisabled();
  // Its daemon leaves while the dialog is open.
  await pushChange(page, { kind: "daemon-status", daemonId: ID, status: "offline" });
  await expect(dialog.getByTestId("no-daemon-waiting")).toBeVisible();
});

for (const width of [1280, 390]) {
  for (const scheme of ["light", "dark"] as const) {
    test(`the message fits and reads at ${width} px, ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await page.setViewportSize({ width, height: 800 });
      await signInToDesk(page, "/?mock-daemons=failed");
      await expect(notice(page, "failed")).toBeVisible();
      expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBe(0);
      const failed = await new AxeBuilder({ page }).include('[data-testid="no-daemon-failed"]').withRules(["color-contrast"]).analyze();
      expect(failed.violations).toEqual([]);
      await pushChange(page, row({ state: "starting" }));
      await expect(notice(page, "waiting")).toBeVisible();
      const waiting = await new AxeBuilder({ page }).include('[data-testid="no-daemon-waiting"]').withRules(["color-contrast"]).analyze();
      expect(waiting.violations).toEqual([]);
    });
  }
}
