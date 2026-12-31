// #3061 T034: what a project's flow combines to, on the real client over a fake socket and on the mock.
import type { ProjectFlow } from "../../src";
import { createMockApi } from "../../src/mock";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { FakeClock, FakeTransport } from "../fakes";

const APP = "remote:github.com/acme-org/app";
const FLOW: ProjectFlow = { kind: "mistakes", commit: "1a2b3c4", mistakes: [{ file: ".micold/flow/flow.toml", line: 4, reason: "wrong" }] };

describe("the flow of a project (#3061)", () => {
  it("is asked for by the project, read as it was sent, and waited for longer than the orchestrator takes", async () => {
    const transport = new FakeTransport();
    const clock = new FakeClock();
    const api = new RealOrchestratorApi(transport, clock, { random: () => 1 });
    const snap = api.getSnapshot();
    transport.accept();
    transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
    await snap;
    const read = api.getProjectFlow(APP);
    const asked = transport.sent.at(-1)!;
    expect(asked).toEqual({ id: asked.id, type: "get_project_flow", project: APP });
    clock.advance(11_000);
    transport.deliver({ id: asked.id as number, type: "project_flow", flow: FLOW });
    expect(await read).toEqual(FLOW);

    const unknown = api.getProjectFlow("remote:github.com/no/one");
    transport.deliver({ id: transport.sent.at(-1)!.id as number, type: "error", code: "refused", reason: "not_found", message: "x" });
    await expect(unknown).rejects.toMatchObject({ code: "refused", reason: "not_found" });
  });

  it("is asked for two projects at a time, so that many projects and a slow GitHub cost none its answer", async () => {
    const transport = new FakeTransport();
    const clock = new FakeClock();
    const api = new RealOrchestratorApi(transport, clock, { random: () => 1 });
    const snap = api.getSnapshot();
    transport.accept();
    transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
    await snap;
    const asked = () => transport.sent.filter((m) => m.type === "get_project_flow");
    const projects = Array.from({ length: 9 }, (_, n) => `remote:github.com/acme-org/p${n}`);
    const reads = projects.map((project) => api.getProjectFlow(project));
    const answered = Promise.all(reads);
    answered.catch(() => undefined);
    // Each round takes the orchestrator its longest; a request's time runs from when it is sent.
    for (let done = 0; done < projects.length; done += 2) {
      const round = asked().slice(done);
      expect(round.map((m) => m.project)).toEqual(projects.slice(done, done + 2));
      clock.advance(10_000);
      for (const m of round) transport.deliver({ id: m.id as number, type: "project_flow", flow: FLOW });
      await new Promise((next) => setTimeout(next, 0));
    }
    expect(await answered).toEqual(projects.map(() => FLOW));
  });

  it("gives a reading's place to the next one also when it failed, and fails the waiting ones with the connection", async () => {
    const transport = new FakeTransport();
    const clock = new FakeClock();
    const api = new RealOrchestratorApi(transport, clock, { random: () => 1 });
    const snap = api.getSnapshot();
    transport.accept();
    transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
    await snap;
    const asked = () => transport.sent.filter((m) => m.type === "get_project_flow");
    const later = () => new Promise((next) => setTimeout(next, 0));
    const read = (name: string) => api.getProjectFlow(`remote:github.com/acme-org/${name}`).then(() => "read", (e: { code: string }) => e.code);
    const [a, b, c, d] = [read("a"), read("b"), read("c"), read("d")];
    transport.deliver({ id: asked()[0]!.id as number, type: "error", code: "refused", reason: "not_found", message: "x" });
    expect(await a).toBe("refused");
    await later();
    expect(asked()).toHaveLength(3);
    clock.advance(15_000);
    expect([await b, await c]).toEqual(["timeout", "timeout"]);
    await later();
    expect(asked()).toHaveLength(4);
    transport.deliver({ id: asked()[3]!.id as number, type: "project_flow", flow: FLOW });
    expect(await d).toBe("read");

    const waiting = [read("e"), read("f"), read("g")];
    transport.drop();
    expect(await Promise.all(waiting)).toEqual(["unavailable", "unavailable", "unavailable"]);
    expect(asked()).toHaveLength(6);
  });

  it("is the light flow in the mock until a test sets another, and refused for an unknown project", async () => {
    const { api, control } = createMockApi();
    const light = await api.orchestrator.getProjectFlow(APP);
    expect(light).toMatchObject({ kind: "combined", has_files: false, worker_prompt: "none", repository: "app" });
    control.setProjectFlow(APP, FLOW);
    expect(await api.orchestrator.getProjectFlow(APP)).toEqual(FLOW);
    control.setProjectFlow(APP, () => Promise.reject(new Error("no")));
    await expect(api.orchestrator.getProjectFlow(APP)).rejects.toThrow("no");
    await expect(api.orchestrator.getProjectFlow("remote:github.com/no/one")).rejects.toMatchObject({ code: "refused", reason: "not_found" });
  });
});
