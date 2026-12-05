// #2061 M6c3 (T260): the new worktree's first prompt on the real client over a fake socket, and on the mock (contracts/prompt-prefill-ws.md).
import { createMockApi } from "../../src/mock";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { daemonId, locationId, projectId } from "../../src/types";
import { FakeClock, FakeTransport } from "../fakes";

async function connected() {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
  await snap;
  return { transport, api, lastId: () => transport.sent.at(-1)!.id as number };
}

const [d1, p1, l1] = [daemonId("d1"), projectId("p1"), locationId("p1#fix-42_crash")];

describe("RealOrchestratorApi prompt prefill (#2061 M6c3)", () => {
  it("asks the orchestrator to render the template for a worktree and its issue title", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.renderPromptTemplate(d1, p1, l1, "Crash");
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "render_prompt_template", daemon: "d1", project: "p1", location: "p1#fix-42_crash", issue_title: "Crash" });
    transport.deliver({ id: lastId(), type: "rendered_prompt", text: "Fix #42 Crash" });
    expect(await read).toBe("Fix #42 Crash");
  });

  it("sends no title it does not hold and reads an answer without text as none", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.renderPromptTemplate(d1, p1, l1);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "render_prompt_template", daemon: "d1", project: "p1", location: "p1#fix-42_crash" });
    transport.deliver({ id: lastId(), type: "rendered_prompt" });
    expect(await read).toBeNull();
  });

  it("sends a session's first prompt with its create, and none when it is blank", async () => {
    const { api, transport, lastId } = await connected();
    const where = { daemon: d1, project: p1, location: l1 };
    const first = api.createSession(where, { provider: "claude_code" }, { structured: true, prompt: "Fix #42" });
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "create_session", daemon: "d1", project: "p1", location: "p1#fix-42_crash", kind: { provider: "claude_code" }, structured: true, prompt: "Fix #42" });
    transport.deliver({ id: lastId(), type: "session_created", session: "s1" });
    await first;
    const blank = api.createSession(where, { provider: "claude_code" }, { prompt: "  " });
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "create_session", daemon: "d1", project: "p1", location: "p1#fix-42_crash", kind: { provider: "claude_code" } });
    transport.deliver({ id: lastId(), type: "session_created", session: "s2" });
    await blank;
  });
});

describe("mock prompt prefill (#2061 M6c3)", () => {
  it("renders the daemon's template with the issue title only, and none for a blank one", async () => {
    const { orchestrator } = createMockApi().api;
    expect(await orchestrator.renderPromptTemplate(d1, p1, l1, "Crash")).toBeNull();
    await orchestrator.updateSettings(d1, { defaultPromptTemplate: "Fix {issue_title} on {branch} {{ok}}" });
    expect(await orchestrator.renderPromptTemplate(d1, p1, l1, "Crash")).toBe("Fix Crash on  {ok}");
    for (const bad of ["Fix {issuee_title}", "Fix {", "Fix }"]) {
      await orchestrator.updateSettings(d1, { defaultPromptTemplate: bad });
      expect(await orchestrator.renderPromptTemplate(d1, p1, l1, "Crash")).toBeNull();
    }
  });
});
