// #3061 T012: which steps of a task ran, on the real client over a fake socket and on the mock.
import type { TaskSteps } from "../../src";
import { createMockApi } from "../../src/mock";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { FakeClock, FakeTransport } from "../fakes";

const STEPS: TaskSteps = {
  version: "1798329600000.41",
  steps: {
    standing: { action: "review", step: "review/1", name: "review", stopped: false },
    actions: [{ action: "check", column: "implement", state: { kind: "skipped", reason: "none yet" }, steps: [] }],
  },
};

describe("the steps of a task (#3061)", () => {
  it("are asked for by the task and read as they were sent", async () => {
    const transport = new FakeTransport();
    const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
    const snap = api.getSnapshot();
    transport.accept();
    transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
    await snap;
    const read = api.getTaskSteps("t1");
    const asked = transport.sent.at(-1)!;
    expect(asked).toEqual({ id: asked.id, type: "get_task_steps", task: "t1" });
    transport.deliver({ id: asked.id as number, type: "task_steps", ...STEPS });
    expect(await read).toEqual(STEPS);

    const unknown = api.getTaskSteps("t2");
    transport.deliver({ id: transport.sent.at(-1)!.id as number, type: "error", code: "refused", reason: "not_found", message: "x" });
    await expect(unknown).rejects.toMatchObject({ code: "refused", reason: "not_found" });
  });

  it("are refused by the mock until a test sets them", async () => {
    const { api, control } = createMockApi();
    await expect(api.orchestrator.getTaskSteps("t1")).rejects.toMatchObject({ code: "refused", reason: "not_found" });
    control.setTaskSteps("t1", STEPS);
    expect(await api.orchestrator.getTaskSteps("t1")).toEqual(STEPS);
  });
});
