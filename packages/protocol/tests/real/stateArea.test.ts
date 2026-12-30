// #3160: the state area and the implementation rules on the real client: the requests it sends and the answers it reads.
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

describe("the state area and the rules on the real client (#3160)", () => {
  it("lists, reads and writes files, naming a version only when there is one", async () => {
    const { api, exchange } = await connected();
    const files = [{ path: "memory.md", size: 0, editable: true }];
    expect(await exchange(() => api.listStateFiles("c"), { type: "state_files", files })).toEqual({ sent: { type: "list_state_files", coordinator: "c" }, got: files });
    expect(await exchange(() => api.readStateFile("c", "memory.md"), { type: "state_file", content: "x", version: "v", editable: true })).toEqual({ sent: { type: "read_state_file", coordinator: "c", path: "memory.md" }, got: { content: "x", version: "v", editable: true } });
    expect((await exchange(() => api.readStateFile("c", "big"), { type: "state_file", version: "v", editable: false })).got).toEqual({ version: "v", editable: false });
    const written = { type: "state_file_written", outcome: { outcome: "written", version: "w" } };
    expect(await exchange(() => api.writeStateFile("c", "notes/a", "x", "v"), written)).toEqual({ sent: { type: "write_state_file", coordinator: "c", path: "notes/a", content: "x", base: "v" }, got: written.outcome });
    expect((await exchange(() => api.writeStateFile("c", "notes/a", "x"), written)).sent).toEqual({ type: "write_state_file", coordinator: "c", path: "notes/a", content: "x" });
  });

  it("reads and sets a project's rules", async () => {
    const { api, exchange } = await connected();
    const rules = { project: "p", text: "t", version: "v" };
    expect(await exchange(() => api.implementationRules("p"), { type: "implementation_rules", rules })).toEqual({ sent: { type: "get_implementation_rules", project: "p" }, got: rules });
    expect(await exchange(() => api.setImplementationRules("p", "t", "v"), { type: "implementation_rules_saved", saved: true, rules })).toEqual({ sent: { type: "set_implementation_rules", project: "p", text: "t", base: "v" }, got: { saved: true, rules } });
  });

  it("reads an answer of another type as internal", async () => {
    const { api, exchange } = await connected();
    const asks: (() => Promise<unknown>)[] = [() => api.listStateFiles("c"), () => api.readStateFile("c", "a"), () => api.writeStateFile("c", "a", "x"), () => api.implementationRules("p"), () => api.setImplementationRules("p", "t", "v")];
    for (const ask of asks) await expect(exchange(ask, { type: "ok" })).rejects.toEqual(new ApiError("internal"));
  });
});
