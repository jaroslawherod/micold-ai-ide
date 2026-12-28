// #2996 US3 (T069): a coordinator's proposal answered in the chat's item area and under "Needs you", and the
// project's worker settings, against the mock that `packages/protocol/tests/workerTuning.test.ts` holds to the
// contract. The same against a real orchestrator and daemon is the last case (T073).
import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";
import { BOARD_PROJECT, createCoordinator, openSettings, openSettingsPage, provisionMock, pushChange, signInToDesk } from "./helpers";

const RULES = ["color-contrast", "button-name", "label", "aria-allowed-attr", "aria-required-attr", "aria-valid-attr", "aria-valid-attr-value"];
const WIDE = { width: 1440, height: 900 };
const PHONE = { width: 390, height: 844 };

const proposal = (id: string, extra: Record<string, unknown> = {}, question: Record<string, unknown> = {}) => ({
  kind: "upsert",
  entity: {
    type: "question",
    value: {
      request_id: id, coordinator: "coord-1", asker_session: "s1", subject: "server subject", body: "", options: ["Confirm", "Decline"], created_at: 1, escalated: true, user_only: true, status: "pending", ...question,
      proposal: {
        id, project: BOARD_PROJECT, setting: "memory", old_value: "4Gi", new_value: "8Gi", reason: "The build was killed while linking.",
        evidence: [{ id: "e1", kind: "out_of_memory", count: 3, first_at: 1, last_at: 60, measured: "2 killed", value_in_force: "4Gi" }],
        user_asked: false, affects: { workers: 2, restarts: 1 }, coordinator: "coord-1", created_at: 1, state: "open", ...extra,
      },
    },
  },
});

/** The desk of `tuner` at `size`; on a phone the first waiting item is above the chat, else in the right column. */
async function desk(page: Page, size: { width: number; height: number }): Promise<void> {
  await page.setViewportSize(size);
  await page.emulateMedia({ reducedMotion: "reduce" });
  await signInToDesk(page);
  await createCoordinator(page, "tuner");
}
const card = (page: Page, id: string) => page.getByTestId(`question-${id}`);
const group = (page: Page) => page.getByTestId(`project-group-workers-${BOARD_PROJECT}`);
const accessible = async (page: Page, selector: string) => expect((await new AxeBuilder({ page }).include(selector).withRules(RULES).analyze()).violations).toEqual([]);
const inside = async (page: Page) => expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);

for (const [name, size] of [["wide", WIDE], ["phone", PHONE]] as const) {
  test(`${name}: a proposal is read and confirmed in place, in one press (s8)`, async ({ page }) => {
    await desk(page, size);
    await pushChange(page, proposal("p1", { above_limit: "6Gi", replaces_value: "7Gi", reason: "The build was killed while linking. ".repeat(12) }));
    const shown = card(page, "p1");
    await expect(shown).toHaveRole("group");
    await expect(shown).toHaveAccessibleName(/^Change the memory limit of the workers of /);
    await expect(shown).toContainText("4 GiB");
    await expect(shown).toContainText("Above the administrator's limit of 6 GiB.");
    await expect(shown).toContainText("Out of memory · 3 times");
    await shown.getByRole("button", { name: "Show the whole reason" }).click();
    await expect(shown.getByRole("button", { name: "Show the whole reason" })).toHaveAttribute("aria-expanded", "true");
    await inside(page);
    await accessible(page, '[data-testid="question-p1"]');
    await expect(shown.getByRole("button", { name: "Decline: Memory limit: 8 GiB" })).toHaveText("Decline");
    await shown.getByRole("button", { name: "Confirm: Memory limit: 8 GiB" }).click();
    await expect(shown).toHaveCount(0);
    await expect(page.getByRole("dialog")).toHaveCount(0);
  });

  test(`${name}: declined with a note, by the keyboard`, async ({ page }) => {
    await desk(page, size);
    await pushChange(page, proposal("p1"));
    await page.getByTestId("proposal-note-p1").focus();
    await page.keyboard.type("Too much");
    await expect(page.getByTestId("proposal-confirm-p1")).toBeDisabled();
    await page.keyboard.press("Tab");
    await expect(page.getByTestId("proposal-decline-p1")).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(card(page, "p1")).toHaveCount(0);
    const stored = await page.evaluate(() => (globalThis as unknown as { __micoldMock: { question(id: string): { proposal: { state: string; note: string } } } }).__micoldMock.question("p1").proposal);
    expect(stored).toMatchObject({ state: "declined", note: "Too much" });
  });

  test(`${name}: the settings list a change, and it is reverted in one press (s4, s5)`, async ({ page }) => {
    await desk(page, size);
    await pushChange(page, proposal("p1"));
    await page.getByTestId("proposal-confirm-p1").click();
    await openSettings(page, "projects");
    await expect(group(page).getByTestId("worker-setting-memory")).toContainText("8 GiB");
    await expect(group(page)).toContainText("Proposed by tuner, confirmed by you");
    await inside(page);
    await accessible(page, `[data-testid="project-group-workers-${BOARD_PROJECT}"]`);
    await group(page).getByRole("button", { name: /^Revert Memory limit: from / }).click();
    await expect(group(page).getByTestId("worker-revert-outcome")).toContainText("Reverted.");
    await expect(group(page).getByTestId("worker-setting-memory")).toContainText("4 GiB");
    await expect(group(page)).toContainText("Reverted by you");
    await expect(page.getByRole("dialog")).toHaveCount(0);
  });
}

// #3110 US2: the memory request beside the limit.
const pod = (limit: string, request: string) => ({ limit, request, follows: limit === request });
const both = {
  limit: proposal("limit", { old_value: "4Gi", new_value: "8Gi", memory: { now: pod("4Gi", "4Gi"), next: pod("8Gi", "8Gi") } }),
  request: proposal("request", { setting: "memory_request", old_value: "4Gi", new_value: "2Gi", user_asked: true, evidence: [], affects: { workers: 2, restarts: 0 }, memory: { now: pod("4Gi", "4Gi"), next: pod("4Gi", "2Gi") } }),
};

for (const [name, size, order] of [["wide", WIDE, ["limit", "request"]], ["phone", PHONE, ["request", "limit"]]] as const) {
  test(`${name}: a limit and a request are confirmed by the keyboard, the ${order[0]} first (#3110 s1 to s4)`, async ({ page }) => {
    await desk(page, size);
    // A phone has one card above the chat at a time, the first that waits.
    for (const id of order) await pushChange(page, both[id]);
    const next = (id: string, value: string) => page.getByTestId(`proposal-next-${id === "limit" ? "limit" : "request"}-${id}`).filter({ hasText: value });
    if (size === WIDE) {
      await expect(card(page, "limit")).toHaveAccessibleName(/^Change the memory limit of the workers of /);
      await expect(page.getByTestId("proposal-next-request-limit")).toHaveText(/^8\sGiB, the same as the limit$/);
      await expect(card(page, "request")).toHaveAccessibleName(/^Change the memory request of the workers of /);
      await expect(card(page, "request")).toContainText("No worker is started again for it.");
      await accessible(page, '[data-testid="question-request"]');
    }
    await inside(page);
    for (const id of order) {
      const confirm = page.getByTestId(`proposal-confirm-${id}`);
      await confirm.scrollIntoViewIfNeeded();
      await expect(next(id, id === "limit" ? "8" : "2")).toBeVisible();
      await inside(page);
      await confirm.focus();
      await page.keyboard.press("Enter");
      await expect(card(page, id)).toHaveCount(0);
      if (id === order[0]) {
        const other = order[1];
        // The other one is still open and has the values of now.
        await expect(page.getByTestId(`proposal-next-limit-${other}`)).toHaveText(/^8\sGiB$/);
        await expect(page.getByTestId(`proposal-next-request-${other}`)).toHaveText(/^2\sGiB$/);
      }
    }
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await openSettings(page, "projects");
    await expect(group(page).getByTestId("worker-setting-memory")).toContainText(/Memory limit8\sGiB/);
    await expect(group(page).getByTestId("worker-setting-memory_request")).toContainText(/Memory request2\sGiBConfirmed for this project/);
    await expect(group(page).locator('[data-testid^="worker-change-change-"]')).toHaveCount(2);
    await inside(page);
    await accessible(page, `[data-testid="project-group-workers-${BOARD_PROJECT}"]`);
    const back = group(page).getByRole("button", { name: /^Revert Memory request: from none of its own to 2/ });
    await back.focus();
    await page.keyboard.press("Enter");
    await expect(group(page).getByTestId("worker-setting-memory_request")).toContainText(/8\sGiBThe same as the limit/);
  });

  test(`${name}: a request that was cut says so, and a viewer sees both values (#3110 s8)`, async ({ page }) => {
    await desk(page, size);
    await setWorkers(page, {
      settings: [
        { setting: "memory", value: "4Gi", source: "template", allowed: { min: "1Gi", max: "12Gi" } },
        { setting: "memory_request", value: "4Gi", source: "project", mark: "cut_to_memory_limit", allowed: { min: "1Gi", max: "12Gi" } },
      ],
      changes: [],
    });
    await pushChange(page, both.request);
    await provisionMock(page, "setRole", "viewer");
    await expect(page.getByTestId("proposal-next-request-request")).toBeVisible();
    await expect(card(page, "request").getByRole("button", { name: /^(Confirm|Decline)/ })).toHaveCount(0);
    // A viewer has one page, with no sections.
    await openSettingsPage(page);
    const request = group(page).getByTestId("worker-setting-memory_request");
    await expect(request).toContainText("Cut to the memory limit");
    await inside(page);
    await expect(group(page).getByRole("button", { name: /^Revert/ })).toHaveCount(0);
  });
}

// #2996 T095 (US5 s1, s5; US6 s2): the texts of delivery 2.
const SCRIPT = { old: "set -e\napt-get install -y jq\n", next: "set -e\napt-get install -y jq protobuf-compiler\n" };
const scriptDiff = {
  kind: "text",
  hunks: [{
    old_start: 1, old_len: 2, new_start: 1, new_len: 2, section: "", old_no_newline: false, new_no_newline: false,
    lines: [
      { kind: "context", text: "set -e", old: 1, new: 1 },
      { kind: "removed", text: "apt-get install -y jq", old: 2 },
      { kind: "added", text: "apt-get install -y jq protobuf-compiler", new: 2 },
    ],
  }],
};
const setWorkers = (page: Page, view: Record<string, unknown>) =>
  page.evaluate(([p, v]) => (globalThis as unknown as { __micoldMock: { setWorkerSettings(p: string, v: unknown): void } }).__micoldMock.setWorkerSettings(p as string, v), [BOARD_PROJECT, view] as const);

for (const [name, size] of [["wide", WIDE], ["phone", PHONE]] as const) {
  test(`${name}: a script is read whole and as a difference, confirmed and reverted (US5 s1)`, async ({ page }) => {
    await desk(page, size);
    await setWorkers(page, { settings: [{ setting: "startup_script", value: SCRIPT.old, source: "project" }], changes: [] });
    await pushChange(page, proposal("p1", { setting: "startup_script", old_value: SCRIPT.old, new_value: SCRIPT.next, diff: scriptDiff }));
    const shown = card(page, "p1");
    await expect(shown).toHaveAccessibleName(/^Change the start-up script of the workers of /);
    await expect(shown.getByTestId("proposal-diff-p1")).toContainText("- apt-get install -y jq");
    await expect(shown.getByTestId("proposal-diff-p1")).toContainText("+ apt-get install -y jq protobuf-compiler");
    await expect(shown.getByTestId("proposal-text-p1")).toHaveText(SCRIPT.next);
    await inside(page);
    await accessible(page, '[data-testid="question-p1"]');
    await shown.getByRole("button", { name: "Confirm: Start-up script: 2 lines" }).click();
    await expect(shown).toHaveCount(0);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await openSettings(page, "projects");
    const row = group(page).getByTestId("worker-setting-startup_script");
    await row.getByRole("button", { name: "Show the text: Start-up script" }).click();
    await expect(row).toContainText("protobuf-compiler");
    await group(page).getByRole("button", { name: /^Show the texts: Start-up script/ }).click();
    await expect(group(page).locator('[data-testid^="worker-change-old-"]')).toHaveText(SCRIPT.old);
    await inside(page);
    await group(page).getByRole("button", { name: /^Revert Start-up script: from 2 lines to 2 lines/ }).click();
    await expect(group(page).getByTestId("worker-revert-outcome")).toContainText("Reverted.");
    await expect(row).not.toContainText("protobuf-compiler");
  });

  test(`${name}: a long text folds out by the keyboard`, async ({ page }) => {
    await desk(page, size);
    const long = `# Tests\n${"Run every suite of the crate that you changed before you hand over your work.\n".repeat(60)}`;
    await pushChange(page, proposal("p1", { setting: "skill:tests", old_value: null, new_value: long, evidence: [], user_asked: true, affects: { workers: 0, restarts: 0 } }));
    const shown = card(page, "p1");
    const fold = shown.getByRole("button", { name: "The whole new text (61 lines)" });
    await expect(fold).toHaveAttribute("aria-expanded", "false");
    await expect(shown.getByTestId("proposal-text-p1")).toHaveCount(0);
    await fold.focus();
    await page.keyboard.press("Enter");
    await expect(fold).toHaveAttribute("aria-expanded", "true");
    await expect(shown.getByTestId("proposal-text-p1")).toContainText("before you hand over your work.");
    await inside(page);
    await page.getByTestId("proposal-confirm-p1").click();
    await expect(shown).toHaveCount(0);
  });

  test(`${name}: the settings say what is not in effect and how the script ran (US5 s2, s5; US6 s2)`, async ({ page }) => {
    await desk(page, size);
    await setWorkers(page, {
      settings: [
        { setting: "startup_script", value: SCRIPT.next, source: "project", script: { result: "failed", exit_code: 100, duration_ms: 2500, tail: "E: Unable to locate package protobuf-compiler" } },
        { setting: "env:CARGO_HOME", value: "/var/cache/cargo/registry/of/the/workers/of/this/project", source: "project", mark: "not_in_effect", because: "set by the repository github.com/acme-org/app" },
        { setting: "mcp_server:docs", value: '{"command":"docs-server"}', source: "project" },
      ],
      changes: [],
    });
    await openSettings(page, "projects");
    const script = group(page).getByTestId("worker-setting-startup_script");
    await expect(script).toContainText("failed with exit code 100 after 2.5 seconds");
    await script.getByRole("button", { name: "End of its output" }).click();
    await expect(script).toContainText("Unable to locate package");
    const variable = group(page).getByTestId("worker-setting-env:CARGO_HOME");
    await expect(variable).toContainText("Not in effect");
    await expect(variable).toContainText("the repository github.com/acme-org/app sets it itself");
    await expect(group(page).getByTestId("worker-setting-mcp_server:docs")).toContainText("MCP server docs");
    await inside(page);
    await accessible(page, `[data-testid="project-group-workers-${BOARD_PROJECT}"]`);
  });
}

test("a replaced proposal changes nothing, says so and shows the newer one (s9)", async ({ page }) => {
  await desk(page, WIDE);
  await pushChange(page, proposal("p1"));
  await expect(card(page, "p1")).toBeVisible();
  // The newer proposal crosses the answer: this window still shows the old one as open.
  await page.evaluate(
    (changes) => (globalThis as unknown as { __micoldMock: { crossNextAnswer(c: unknown[]): void } }).__micoldMock.crossNextAnswer(changes),
    [proposal("p1", { state: "replaced", affects: { workers: 0, restarts: 0 } }, { status: "dismissed" }), proposal("p2", { new_value: "12Gi" })],
  );
  await page.getByTestId("proposal-confirm-p1").click();
  await expect(page.getByTestId("proposal-outcome-p1")).toHaveText("A newer proposal took its place. Nothing was changed.");
  await expect(page.getByTestId("proposal-confirm-p1")).toHaveCount(0);
  await expect(card(page, "p2")).toContainText("12 GiB");
  await page.getByTestId("question-seen-p1").click();
  await expect(card(page, "p1")).toHaveCount(0);
});

test("a viewer reads a proposal and the settings, and has no buttons (s6)", async ({ page }) => {
  await desk(page, WIDE);
  await pushChange(page, proposal("p0"));
  await page.getByTestId("proposal-confirm-p0").click();
  await pushChange(page, proposal("p1", { old_value: "8Gi", new_value: "10Gi" }));
  await provisionMock(page, "setRole", "viewer");
  await expect(card(page, "p1")).toContainText("10 GiB");
  await expect(card(page, "p1").getByRole("button", { name: /^(Confirm|Decline)/ })).toHaveCount(0);
  await expect(page.getByTestId("proposal-note-p1")).toHaveCount(0);
  await page.getByTestId("settings-open").click();
  await expect(group(page).getByTestId("worker-setting-memory")).toContainText("8 GiB");
  await expect(group(page).getByRole("button", { name: /^Revert/ })).toHaveCount(0);
});

// No second window: the mock lives in the page, so its feed says what another window would have changed.
test("an answer and a revert of another window, simulated by a change of the feed, show without a reload", async ({ page }) => {
  await desk(page, WIDE);
  await pushChange(page, proposal("p1"));
  await expect(card(page, "p1")).toBeVisible();
  await pushChange(page, proposal("p1", { state: "confirmed" }, { status: "answered", answered_by: { kind: "user", name: "Ann" }, answer: "Confirm" }));
  await expect(card(page, "p1")).toHaveCount(0);
  await openSettings(page, "projects");
  await expect(group(page).getByTestId("worker-changes-empty")).toBeVisible();
  const change = { id: "c1", setting: "memory", old_value: null, new_value: "8Gi", coordinator: "coord-1", by: "Ann", reason: "Killed.", at: 60, in_force: true };
  const set = (changes: unknown[]) => page.evaluate(([p, c]) => (globalThis as unknown as { __micoldMock: { setWorkerSettings(p: string, v: unknown): void } }).__micoldMock.setWorkerSettings(p as string, { changes: c }), [BOARD_PROJECT, changes] as const);
  await set([change]);
  await expect(group(page)).toContainText("confirmed by Ann");
  await set([{ ...change, id: "c2", old_value: "8Gi", new_value: null, coordinator: null, reverts: "c1", by: "Ola" }, { ...change, in_force: false }]);
  await expect(group(page)).toContainText("Reverted by Ola");
});

// T073: the same over the real protocol. `crates/micold-orchestrator/tests/orchestrator/worker_tuning_e2e.rs` plays
// the installation, runs this with `playwright.real.config.ts` and then looks at the cluster and the store.
const REAL = process.env.MICOLD_REAL_ORCHESTRATOR;
test("against a real orchestrator and daemon: confirm a memory limit and a request, then revert", async ({ page }) => {
  test.skip(!REAL, "worker_tuning_e2e.rs runs this one");
  // The harness has no sign-in page: the page's refresh gets the token that the harness takes.
  await page.route("http://127.0.0.1:8730/auth/refresh", (route) =>
    route.fulfill({ json: { access_token: process.env.MICOLD_REAL_TOKEN, expires_in: 3600 }, headers: { "access-control-allow-origin": "http://127.0.0.1:8731", "access-control-allow-credentials": "true" } }),
  );
  // The export dials the local stack's port: take the socket to the harness's, from the origin it allows.
  await page.routeWebSocket("ws://127.0.0.1:8730/api/ws", (client) => {
    const server = new WebSocket(`ws://${REAL}/api/ws`, { headers: { origin: "http://127.0.0.1:8731" } } as unknown as string[]);
    const early: (string | Buffer)[] = [];
    client.onMessage((m) => (server.readyState === WebSocket.OPEN ? server.send(m as string) : void early.push(m)));
    server.onopen = () => early.splice(0).forEach((m) => server.send(m as string));
    server.onmessage = (e) => client.send(e.data as string);
    server.onclose = () => void client.close();
    client.onClose(() => server.close());
  });
  await page.setViewportSize(WIDE);
  await page.goto("/");
  const cards = page.locator('[data-testid^="question-"][role="group"]');
  await expect(cards).toHaveCount(2);
  const limit = cards.filter({ hasText: "Change the memory limit" });
  await expect(limit).toContainText("Out of memory · once");
  await expect(limit.locator('[data-testid^="proposal-old-"]')).toHaveText(/^4\sGiB$/);
  await expect(limit.locator('[data-testid^="proposal-next-limit-"]')).toHaveText(/^8\sGiB$/);
  await expect(limit.locator('[data-testid^="proposal-next-request-"]')).toHaveText(/^8\sGiB, the same as the limit$/);
  const settings = page.locator('[data-testid^="project-group-workers-"]').filter({ hasText: "Memory request" });
  const [ofLimit, ofRequest] = [settings.getByTestId("worker-setting-memory"), settings.getByTestId("worker-setting-memory_request")];
  // Before anything is confirmed the request follows the limit.
  const toSettings = async () => {
    await page.getByTestId("settings-open").click();
    await page.getByTestId("settings-section-projects").click();
  };
  await toSettings();
  await expect(ofRequest).toContainText(/4\sGiBThe same as the limit/);
  await page.goBack();
  await limit.getByRole("button", { name: "Confirm: Memory limit: 8 GiB" }).click();
  await expect(cards).toHaveCount(1);
  const request = cards.filter({ hasText: "Change the memory request" });
  await expect(request.locator('[data-testid^="proposal-next-limit-"]')).toHaveText(/^8\sGiB$/);
  await request.getByRole("button", { name: "Confirm: Memory request: 2 GiB" }).click();
  await expect(cards).toHaveCount(0);
  await toSettings();
  await expect(ofLimit).toContainText(/8\sGiBConfirmed for this project/);
  await expect(ofRequest).toContainText(/2\sGiBConfirmed for this project/);
  await settings.getByRole("button", { name: /^Revert Memory limit: / }).click();
  await expect(settings.getByTestId("worker-revert-outcome")).toContainText("Reverted.");
  await expect(ofLimit).toContainText("4 GiB");
  await expect(ofRequest).toContainText("2 GiB");
  await settings.getByRole("button", { name: /^Revert Memory request: / }).click();
  await expect(ofRequest).toContainText(/4\sGiBThe same as the limit/);
});
