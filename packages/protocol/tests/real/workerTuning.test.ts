// #2996 M9: worker proposals and settings on the real client: the requests it sends and the answers it reads.
import { ApiError } from "../../src";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { FakeClock, FakeTransport } from "../fakes";

async function connected() {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
  await snap;
  /** The request that `ask` sends, and what it makes of `reply`. */
  const exchange = async <T>(ask: () => Promise<T>, reply: Record<string, unknown>) => {
    const pending = ask();
    const { id, ...sent } = transport.sent.at(-1)!;
    transport.deliver({ id: id as number, ...reply });
    return { sent, got: await pending };
  };
  return { api, exchange };
}

describe("worker tuning on the real client (#2996)", () => {
  it("answers a proposal, with a note only when there is one", async () => {
    const { api, exchange } = await connected();
    const question = { request_id: "p1" };
    const confirmed = await exchange(() => api.answerWorkerProposal("p1", "confirm"), { type: "worker_proposal_answered", outcome: { outcome: "confirmed" }, question });
    expect(confirmed).toEqual({ sent: { type: "answer_worker_proposal", proposal: "p1", answer: "confirm" }, got: { outcome: { outcome: "confirmed" }, question } });
    const declined = await exchange(() => api.answerWorkerProposal("p1", "decline", "no"), { type: "worker_proposal_answered", outcome: { outcome: "declined" }, question });
    expect(declined.sent).toEqual({ type: "answer_worker_proposal", proposal: "p1", answer: "decline", note: "no" });
  });

  it("reads the settings, also an older page, and reverts", async () => {
    const { api, exchange } = await connected();
    const settings = { project: "p", settings: [], proposals: [], changes: [], more_changes: false };
    expect(await exchange(() => api.workerSettings("p"), { type: "worker_settings", settings })).toEqual({ sent: { type: "worker_settings", project: "p" }, got: settings });
    expect((await exchange(() => api.workerSettings("p", "c9"), { type: "worker_settings", settings })).sent).toEqual({ type: "worker_settings", project: "p", before: "c9" });
    expect(await exchange(() => api.revertWorkerChange("c1"), { type: "worker_change_reverted", outcome: { outcome: "settling" } })).toEqual({ sent: { type: "revert_worker_change", change: "c1" }, got: { outcome: "settling" } });
  });

  it("reads an answer of another type as internal", async () => {
    const { api, exchange } = await connected();
    for (const ask of [() => api.answerWorkerProposal("p", "confirm"), () => api.workerSettings("p"), () => api.revertWorkerChange("c")] as (() => Promise<unknown>)[])
      await expect(exchange(ask, { type: "ok" })).rejects.toEqual(new ApiError("internal"));
  });
});
