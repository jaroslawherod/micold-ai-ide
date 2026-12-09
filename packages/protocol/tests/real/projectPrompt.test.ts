// #2277 M3 T032 (FR-016 to FR-018, mock-vs-real contract): the real client sends a project's default
// prompt as the wire's `default_prompt` (`null` clears) and reads it and its limit back; the mock
// stores, refuses and clears it the same way, so jest and Playwright run what the real stack does.
import { ApiError } from "../../src/api";
import { createMockApi } from "../../src/mock";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { FakeClock, FakeTransport } from "../fakes";

const APP = "remote:github.com/acme-org/app";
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

const reasonOf = async (p: Promise<unknown>) => p.then(() => "resolved", (e: unknown) => (e instanceof ApiError ? `${e.code}:${e.reason ?? ""}` : "other"));

describe("a project's default prompt on the real client (#2277)", () => {
  it("sends the text, and null to clear, as default_prompt", async () => {
    const { api, transport, lastId } = await connected();
    const set = api.updateProject(APP, { defaultPrompt: "Fix {issue_title}" });
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "update_project", project: APP, patch: { default_prompt: "Fix {issue_title}" } });
    transport.deliver({ id: lastId(), type: "project_registry", projects: [{ ...wireRow, default_prompt: "Fix {issue_title}", default_prompt_max: 8000 }] });
    expect(await set).toMatchObject([{ identity: APP, defaultPrompt: "Fix {issue_title}", defaultPromptMax: 8000 }]);
    const clear = api.updateProject(APP, { defaultPrompt: null });
    expect(transport.sent.at(-1)).toMatchObject({ patch: { default_prompt: null } });
    transport.deliver({ id: lastId(), type: "project_registry", projects: [{ ...wireRow, default_prompt_max: 8000 }] });
    expect(await clear).toMatchObject([{ defaultPrompt: null, defaultPromptMax: 8000 }]);
  });

  it("leaves the prompt out of a patch that does not name it", async () => {
    const { api, transport, lastId } = await connected();
    void api.updateProject(APP, { defaultBranch: "main" });
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "update_project", project: APP, patch: { default_branch: "main" } });
  });

  it.each(["unknown_placeholder", "unbalanced_brace", "too_long"])("passes the %s refusal through", async (reason) => {
    const { api, transport, lastId } = await connected();
    const refused = api.updateProject(APP, { defaultPrompt: "x" });
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason, message: reason });
    expect(await reasonOf(refused)).toBe(`refused:${reason}`);
  });
});

describe("the mock stores a project's default prompt as the orchestrator does (#2277)", () => {
  const prompt = async (api: ReturnType<typeof createMockApi>["api"]) => (await api.orchestrator.listProjectRegistry()).find((p) => p.identity === APP);

  it("starts with none and the limit, stores a text, and clears it with null or empty", async () => {
    const { api } = createMockApi();
    expect(await prompt(api)).toMatchObject({ defaultPrompt: null, defaultPromptMax: 8000 });
    await api.orchestrator.updateProject(APP, { defaultPrompt: "Fix {issue_title}" });
    expect(await prompt(api)).toMatchObject({ defaultPrompt: "Fix {issue_title}" });
    await api.orchestrator.updateProject(APP, { defaultPrompt: null });
    expect((await prompt(api))?.defaultPrompt).toBeNull();
    await api.orchestrator.updateProject(APP, { defaultPrompt: "again" });
    await api.orchestrator.updateProject(APP, { defaultPrompt: "" });
    expect((await prompt(api))?.defaultPrompt).toBeNull();
  });

  it("refuses with the daemon-wide reasons and its length, and stores nothing", async () => {
    const { api } = createMockApi();
    await api.orchestrator.updateProject(APP, { defaultPrompt: "keep" });
    for (const [text, reason] of [
      ["Fix {nope}", "unknown_placeholder"],
      ["a } b", "unbalanced_brace"],
      ["x".repeat(8001), "too_long"],
    ] as const) {
      expect(await reasonOf(api.orchestrator.updateProject(APP, { defaultPrompt: text }))).toBe(`refused:${reason}`);
    }
    expect(await prompt(api)).toMatchObject({ defaultPrompt: "keep" });
    await api.orchestrator.updateProject(APP, { defaultPrompt: "y".repeat(8000) });
    expect((await prompt(api))?.defaultPrompt).toHaveLength(8000);
  });
});
