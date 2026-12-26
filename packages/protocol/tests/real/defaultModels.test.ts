// #2992: the default models on the real client, over the frames the orchestrator is checked against
// (`ws_default_models.rs`): the request it sends, and the answer, change and snapshot it decodes.
import { ApiError, type Change, type DefaultModels } from "../../src";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { FakeClock, FakeTransport } from "../fakes";
import frames from "../vectors/default-models-frames.json";

async function connected(snapshot: Record<string, unknown> = {}) {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [], ...snapshot } });
  return { transport, api, snapshot: await snap };
}

describe("default models on the real client (#2992)", () => {
  it("sends each shared request and reads its answer", async () => {
    const { api, transport } = await connected();
    for (const { send, answer } of frames.steps) {
      const pending = api.setDefaultModel(send.role as "coordinator" | "worker", send.model === "default" ? null : send.model);
      const id = transport.sent.at(-1)!.id as number;
      expect(transport.sent.at(-1)).toEqual({ id, ...send });
      transport.deliver({ id, ...answer });
      if (answer.type === "default_models") await expect(pending).resolves.toEqual(answer.default_models);
      else await expect(pending).rejects.toEqual(new ApiError(answer.code as "refused", (answer as { reason?: string }).reason));
    }
  });

  it("decodes the pair of the snapshot and of each change, and keeps it absent until it was read", async () => {
    expect((await connected()).snapshot.defaultModels).toBeUndefined();
    expect((await connected({ default_models: null })).snapshot.defaultModels).toBeUndefined();
    const { api, transport, snapshot } = await connected({ default_models: frames.last });
    expect(snapshot.defaultModels).toEqual(frames.last);
    const seen: Change[] = [];
    api.subscribe(1, (batch) => seen.push(...batch));
    const changes = frames.steps.flatMap((s): { kind: string; default_models: DefaultModels }[] => s.changes);
    transport.deliver({ type: "changes", epoch: 7, changes: changes.map((c, i) => ({ seq: 2 + i, ...c })) });
    expect(seen).toEqual(changes.map((c, i) => ({ seq: 2 + i, kind: "default-models", defaultModels: c.default_models })));
  });

  it("reads an answer of another type as internal", async () => {
    const { api, transport } = await connected();
    const pending = api.setDefaultModel("worker", "haiku");
    transport.deliver({ id: transport.sent.at(-1)!.id as number, type: "ok" });
    await expect(pending).rejects.toEqual(new ApiError("internal"));
  });
});
