// #2996 M9: the mock's proposals and worker settings, held to contracts/client-api.md.
import { ApiError, type QuestionRow, type WorkerProposal } from "../src";
import { createMockApi } from "../src/mock";

const PROJECT = "remote:github.com/acme-org/app";
const proposal = (id: string, over: Partial<WorkerProposal> = {}): WorkerProposal => ({
  id, project: PROJECT, setting: "memory", old_value: "4Gi", new_value: "8Gi", reason: "The build was killed.", evidence: [], user_asked: false,
  affects: { workers: 1, restarts: 1 }, coordinator: "coord-1", created_at: 1, state: "open", ...over,
});
const question = (p: WorkerProposal, over: Partial<QuestionRow> = {}): QuestionRow => ({
  request_id: p.id, coordinator: p.coordinator, asker_session: "s", subject: "Change memory?", body: p.reason, options: ["Confirm", "Decline"], created_at: 1, escalated: true, user_only: true, status: "pending", proposal: p, ...over,
});

async function withProposal(over: Partial<WorkerProposal> = {}) {
  const { api, control } = createMockApi();
  const ask = (p: WorkerProposal, q: Partial<QuestionRow> = {}) => control.pushChange({ kind: "upsert", entity: { type: "question", value: question(p, q) } });
  ask(proposal("p1", over));
  return { orchestrator: api.orchestrator, control, ask };
}
const revision = async (o: ReturnType<typeof createMockApi>["api"]["orchestrator"]) => (await o.getSnapshot()).workerSettings?.find((m) => m.project === PROJECT)?.revision;

describe("worker proposals over the mock (#2996 M9)", () => {
  it("confirms: the value is in force, the change is listed once, and the feed says so", async () => {
    const { orchestrator, control } = await withProposal();
    const before = await revision(orchestrator);
    const { outcome, question: q } = await orchestrator.answerWorkerProposal("p1", "confirm");
    expect(outcome).toEqual({ outcome: "confirmed" });
    expect([q.status, q.proposal!.state, q.proposal!.affects]).toEqual(["answered", "confirmed", { workers: 0, restarts: 0 }]);
    expect(control.question("p1")).toEqual(q);
    const view = await orchestrator.workerSettings(PROJECT);
    expect(view.settings.find((s) => s.setting === "memory")).toMatchObject({ value: "8Gi", source: "project" });
    expect(view.changes).toEqual([expect.objectContaining({ setting: "memory", new_value: "8Gi", coordinator: "coord-1", by: "you", in_force: true })]);
    expect(await revision(orchestrator)).not.toBe(before);
  });

  it("gives a project a text that it had none of, and a revert takes it away again", async () => {
    const { orchestrator } = await withProposal({ setting: "startup_script", old_value: null, new_value: "set -e\n" });
    await orchestrator.answerWorkerProposal("p1", "confirm");
    const { settings, changes } = await orchestrator.workerSettings(PROJECT);
    expect(settings.map((s) => s.setting)).toEqual(["memory", "cpu", "model", "effort", "startup_script"]);
    expect(settings[4]).toEqual({ setting: "startup_script", value: "set -e\n", source: "project" });
    expect(changes[0]).toMatchObject({ old_value: null, new_value: "set -e\n", in_force: true });
    expect(await orchestrator.revertWorkerChange(changes[0]!.id)).toEqual({ outcome: "reverted" });
    expect((await orchestrator.workerSettings(PROJECT)).settings).toHaveLength(4);
  });

  it("declines with a note, and changes nothing", async () => {
    const { orchestrator } = await withProposal();
    const { outcome, question: q } = await orchestrator.answerWorkerProposal("p1", "decline", "Too much");
    expect(outcome).toEqual({ outcome: "declined" });
    expect(q.proposal).toMatchObject({ state: "declined", note: "Too much" });
    expect((await orchestrator.workerSettings(PROJECT)).changes).toEqual([]);
  });

  it("tells a late answer what became of the proposal", async () => {
    const { orchestrator, ask } = await withProposal();
    await orchestrator.answerWorkerProposal("p1", "confirm");
    expect((await orchestrator.answerWorkerProposal("p1", "decline")).outcome).toEqual({ outcome: "already_answered", by: "you", answer: "confirmed" });
    ask(proposal("p2", { state: "replaced" }), { status: "dismissed" });
    ask(proposal("p3", { new_value: "12Gi" }));
    expect((await orchestrator.answerWorkerProposal("p2", "confirm")).outcome).toEqual({ outcome: "replaced", by_proposal: "p3" });
    ask(proposal("p4", { state: "outdated", note: "the value is 5Gi now" }), { status: "dismissed" });
    expect((await orchestrator.answerWorkerProposal("p4", "confirm")).outcome).toEqual({ outcome: "outdated", why: "the value is 5Gi now" });
    ask(proposal("p5", { state: "withdrawn" }), { status: "dismissed" });
    expect((await orchestrator.answerWorkerProposal("p5", "confirm")).outcome).toEqual({ outcome: "withdrawn" });
    ask(proposal("p6", { state: "applying" }));
    expect((await orchestrator.answerWorkerProposal("p6", "confirm")).outcome).toEqual({ outcome: "settling" });
  });

  it("refuses an answer in words, a note beside a confirmation, a long note, an unknown one and a viewer", async () => {
    const { orchestrator, control } = await withProposal();
    await expect(orchestrator.answerQuestion("p1", { option: "Confirm" })).rejects.toEqual(new ApiError("refused", "use_the_proposal"));
    await expect(orchestrator.answerWorkerProposal("p1", "confirm", "ok")).rejects.toEqual(new ApiError("refused", "invalid_answer"));
    await expect(orchestrator.answerWorkerProposal("p1", "decline", "x".repeat(2001))).rejects.toEqual(new ApiError("refused", "invalid_answer"));
    await expect(orchestrator.answerWorkerProposal("nope", "confirm")).rejects.toEqual(new ApiError("refused", "not_found"));
    control.setRole("viewer");
    await expect(orchestrator.answerWorkerProposal("p1", "confirm")).rejects.toEqual(new ApiError("forbidden"));
    expect((await orchestrator.workerSettings(PROJECT)).proposals.map((p) => p.id)).toEqual(["p1"]);
  });

  it("reverts a change that is in force, once, and lists the revert", async () => {
    const { orchestrator } = await withProposal();
    await orchestrator.answerWorkerProposal("p1", "confirm");
    const change = (await orchestrator.workerSettings(PROJECT)).changes[0]!;
    expect(await orchestrator.revertWorkerChange(change.id)).toEqual({ outcome: "reverted" });
    const view = await orchestrator.workerSettings(PROJECT);
    expect(view.changes.map((c) => [c.reverts, c.in_force])).toEqual([[change.id, true], [undefined, false]]);
    expect(view.settings.find((s) => s.setting === "memory")).toMatchObject({ value: "4Gi", source: "template" });
    expect(await orchestrator.revertWorkerChange(change.id)).toEqual({ outcome: "not_in_force" });
    await expect(orchestrator.revertWorkerChange("nope")).rejects.toEqual(new ApiError("refused", "not_found"));
  });
});
