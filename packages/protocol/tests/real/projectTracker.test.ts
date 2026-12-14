// #2341 T012 (FR-006, mock-vs-real contract): the real client sends a project's Jira token as
// `set_project_jira_token` (`null` removes) and reads `saved` back, and dismisses the tracker notice
// as `dismiss_tracker_notice`; the mock keeps the same per-project state, so jest and Playwright run
// what the real stack does. The value is never read back, only `jiraTokenSaved`.
import { createMockApi } from "../../src/mock";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { FakeClock, FakeTransport } from "../fakes";

const APP = "remote:github.com/acme-org/app";
const OTHER = "remote:github.com/acme-org/other";
const wireRow = { identity: APP, name: "app", token_choice: "none", placements: [] };

async function connected() {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
  await snap;
  return { transport, api, lastId: () => transport.sent.at(-1)!.id as number };
}

describe("a project's Jira token and tracker notice on the real client (#2341)", () => {
  it("sends the token, and null to remove, as set_project_jira_token and resolves with saved", async () => {
    const { api, transport, lastId } = await connected();
    const set = api.setProjectJiraToken(APP, "s3cret");
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "set_project_jira_token", project: APP, token: "s3cret" });
    transport.deliver({ id: lastId(), type: "jira_token", saved: true });
    expect(await set).toBe(true);
    const clear = api.setProjectJiraToken(APP, null);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "set_project_jira_token", project: APP, token: null });
    transport.deliver({ id: lastId(), type: "jira_token", saved: false });
    expect(await clear).toBe(false);
  });

  it("sends dismiss_tracker_notice and resolves on ok", async () => {
    const { api, transport, lastId } = await connected();
    const done = api.dismissTrackerNotice(APP);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "dismiss_tracker_notice", project: APP });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(done).resolves.toBeUndefined();
  });

  it("reads the tracker and jira_token_saved of a registry row", async () => {
    const { api, transport, lastId } = await connected();
    const tracker = { kind: "jira", origin: "user", github: {}, notice: "githubIssuesTurnedOff", noticeDismissed: false };
    const list = api.listProjectRegistry();
    transport.deliver({ id: lastId(), type: "project_registry", projects: [{ ...wireRow, tracker, jira_token_saved: true }, { ...wireRow, identity: OTHER }] });
    expect(await list).toMatchObject([{ identity: APP, tracker, jiraTokenSaved: true }, { identity: OTHER, tracker: null, jiraTokenSaved: false }]);
  });
});

describe("the mock keeps a project's Jira token and tracker notice as the orchestrator does (#2341)", () => {
  const row = async (api: ReturnType<typeof createMockApi>["api"], identity: string) => (await api.orchestrator.listProjectRegistry()).find((p) => p.identity === identity);

  it("lists no tracker and no saved token by default", async () => {
    const { api } = createMockApi();
    expect(await row(api, APP)).toMatchObject({ tracker: null, jiraTokenSaved: false });
  });

  it("saves and removes a token for one project only, never exposing the value", async () => {
    const { api } = createMockApi();
    await api.orchestrator.updateProject(OTHER, {});
    expect(await api.orchestrator.setProjectJiraToken(APP, "s3cret")).toBe(true);
    expect(await row(api, APP)).toMatchObject({ jiraTokenSaved: true });
    expect(JSON.stringify(await api.orchestrator.listProjectRegistry())).not.toContain("s3cret");
    expect(await row(api, OTHER)).toMatchObject({ jiraTokenSaved: false });
    expect(await api.orchestrator.setProjectJiraToken(APP, null)).toBe(false);
    expect(await row(api, APP)).toMatchObject({ jiraTokenSaved: false });
  });

  it("dismisses a pending notice: notice null, noticeDismissed true", async () => {
    const { api } = createMockApi();
    await api.orchestrator.updateProject(APP, { tracker: { kind: "jira", origin: "migrated", github: {}, notice: "githubIssuesTurnedOff", noticeDismissed: false } });
    await api.orchestrator.dismissTrackerNotice(APP);
    expect((await row(api, APP))?.tracker).toMatchObject({ kind: "jira", notice: null, noticeDismissed: true });
  });
});
