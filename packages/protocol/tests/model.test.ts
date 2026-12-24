// #1737 M2: the model option list, the typed-name rule, and the model at create in the mock and the real client.
import { createMockApi } from "../src/mock";
import { RealOrchestratorApi } from "../src/real/RealOrchestratorApi";
import { ApiError } from "../src/api";
import { modelValues, shortcutModels, validateModelName } from "../src/model";
import { daemonId, locationId, projectId } from "../src/types";
import { FakeClock, FakeTransport } from "./fakes";

const where = { daemon: daemonId("d1"), project: projectId("p1"), location: locationId("l1") };

describe("modelValues", () => {
  it("offers the agent's list, Default first, and the current choice when it is not in it", () => {
    expect(modelValues([{ value: "sonnet" }, { value: "opus" }], "claude_code", "sonnet")).toEqual(["default", "sonnet", "opus"]);
    expect(modelValues([{ value: "default" }, { value: "haiku" }], "claude_code", "my-model")).toEqual(["default", "haiku", "my-model"]);
  });

  it("falls back to the provider's shortcuts when nothing was reported", () => {
    expect(modelValues(undefined, "claude_code", "default")).toEqual(["default", "sonnet", "opus", "haiku"]);
    expect(modelValues([], undefined, "opus")).toEqual(["default", "sonnet", "opus", "haiku"]);
    expect(shortcutModels("codex")).toEqual([]);
    expect(modelValues(undefined, "codex", "default")).toEqual(["default"]);
  });
});

describe("validateModelName", () => {
  it.each([
    ["", "blank"],
    ["   ", "blank"],
    ["my model", "whitespace"],
    ["a\tb", "whitespace"],
    ["-x", "flag"],
    ["a".repeat(129), "too_long"],
    ["é".repeat(65), "too_long"],
  ])("refuses %j as %s", (name, problem) => {
    expect(validateModelName(name)).toBe(problem);
  });

  it.each(["opus", "claude-sonnet-5-5", "a".repeat(128), "é".repeat(64)])("accepts %j", (name) => {
    expect(validateModelName(name)).toBeNull();
  });
});

describe("the model at create", () => {
  it("is sent when chosen and left out otherwise (real client)", async () => {
    const transport = new FakeTransport();
    const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
    const snap = api.getSnapshot();
    transport.accept();
    transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot: { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] } });
    await snap;
    const lastId = () => transport.sent.at(-1)!.id as number;
    const created = api.createSession(where, { provider: "claude_code" }, { structured: true, model: "opus" });
    expect(transport.sent.at(-1)).toMatchObject({ type: "create_session", structured: true, model: "opus" });
    transport.deliver({ id: lastId(), type: "session_created", session: "s9" });
    await created;
    const plain = api.createSession(where, { provider: "claude_code" }, { structured: true });
    expect(transport.sent.at(-1)).not.toHaveProperty("model");
    transport.deliver({ id: lastId(), type: "session_created", session: "s10" });
    await plain;
  });

  it("lands on the mock's row with its provider", async () => {
    const { api } = createMockApi();
    const snap = await api.orchestrator.getSnapshot();
    const loc = snap.locations[0]!;
    const project = snap.projects.find((p) => p.id === loc.projectId)!;
    const at = { daemon: project.daemonId, project: project.id, location: loc.id };
    const id = await api.orchestrator.createSession(at, { provider: "claude_code" }, { model: "opus" });
    const row = (await api.orchestrator.getSnapshot()).sessions.find((s) => s.id === id)!;
    expect(row).toMatchObject({ provider: "claude_code", model: "opus", kind: "structured" });
  });

  it("is refused by the mock for a name the agent does not know, with a marker", async () => {
    const { api } = createMockApi();
    const snap = await api.orchestrator.getSnapshot();
    const loc = snap.locations[0]!;
    const project = snap.projects.find((p) => p.id === loc.projectId)!;
    const at = { daemon: project.daemonId, project: project.id, location: loc.id };
    const id = await api.orchestrator.createSession(at, { provider: "claude_code" });
    const ref = { daemon: project.daemonId, session: id };
    await expect(api.orchestrator.setModel(ref, "refuse-me")).rejects.toBeInstanceOf(ApiError);
    const entries = await api.orchestrator.readSession({ ...ref, project: project.id });
    expect(entries.at(-1)).toMatchObject({ kind: "model_refused", model: "refuse-me" });
    await api.orchestrator.setModel(ref, "opus");
    expect((await api.orchestrator.readSession({ ...ref, project: project.id })).at(-1)).toMatchObject({ kind: "model_changed", text: "opus" });
  });
});
