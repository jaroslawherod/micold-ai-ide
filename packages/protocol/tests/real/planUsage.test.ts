// #2061 M6c2 (T256): a daemon's Claude plan usage on the real client over a fake socket, and on the mock (contracts/plan-usage-ws.md).
import { createMockApi } from "../../src/mock";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { daemonId } from "../../src/types";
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

const d1 = daemonId("d1");

describe("RealOrchestratorApi plan usage (#2061 M6c2)", () => {
  it("asks for the daemon's usage and reads its windows, headline and threshold", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.getPlanUsage(d1);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type: "get_plan_usage", daemon: "d1" });
    transport.deliver({
      id: lastId(),
      type: "plan_usage",
      usage: { windows: [{ key: "five_hour", name: "5-hour", used_tenths: 420, resets_at: 1_800_000_000 }, { key: "seven_day", name: "Weekly", used_tenths: 835 }], headline: 1, warn_percent: 80, obtained_at: 1_799_990_000 },
    });
    expect(await read).toEqual({
      windows: [{ key: "five_hour", name: "5-hour", usedTenths: 420, resetsAt: 1_800_000_000 }, { key: "seven_day", name: "Weekly", usedTenths: 835 }],
      headline: 1,
      warnPercent: 80,
      obtainedAt: 1_799_990_000,
    });
  });

  it("reads an answer without usage as none", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.getPlanUsage(d1);
    transport.deliver({ id: lastId(), type: "plan_usage" });
    expect(await read).toBeNull();
  });

  it("passes the daemon's refusal through", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.getPlanUsage(d1);
    transport.deliver({ id: lastId(), type: "error", code: "daemon_unreachable", message: "x" });
    await expect(read).rejects.toMatchObject({ code: "daemon_unreachable" });
  });
});

describe("the mock's plan usage (#2061 M6c2)", () => {
  it("holds none until the test sets it, and none again once cleared", async () => {
    const { api, control } = createMockApi();
    expect(await api.orchestrator.getPlanUsage(d1)).toBeNull();
    const usage = { windows: [{ key: "five_hour", name: "5-hour", usedTenths: 420 }], headline: 0, warnPercent: 80, obtainedAt: 1 };
    control.setPlanUsage(d1, usage);
    expect(await api.orchestrator.getPlanUsage(d1)).toEqual(usage);
    control.setPlanUsage(d1, null);
    expect(await api.orchestrator.getPlanUsage(d1)).toBeNull();
  });
});
