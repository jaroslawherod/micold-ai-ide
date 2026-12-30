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
