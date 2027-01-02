// #2061 T052: the real client's transcript handle and prompt, over a fake socket
// (contracts/structured-ws.md), and its close when the session or its daemon goes away.
import { ApiError, type TranscriptEvent } from "../../src/api";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { daemonId, locationId, projectId, sessionId } from "../../src/types";
import { FakeClock, FakeTransport } from "../fakes";

const snapshot = { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] };

async function connected() {
  const transport = new FakeTransport();
  const clock = new FakeClock();
  const api = new RealOrchestratorApi(transport, clock, { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot });
  await snap;
  const lastId = () => transport.sent.at(-1)!.id as number;
  return { transport, clock, api, lastId };
}

const d1 = daemonId("d1");
const s9 = sessionId("s9");
const ref = { daemon: d1, project: projectId("p1"), session: s9 };
const entry = (seq: number, text: string) => ({ seq, role: "assistant", kind: "text", text, truncated: false });

async function opened() {
  const c = await connected();
  const events: TranscriptEvent[] = [];
  const handle = c.api.openTranscript(ref);
  handle.onEvent((e) => events.push(e));
  return { ...c, events, handle };
}

describe("RealOrchestratorApi transcript (#2061 M3b)", () => {
  it("opens a transcript, takes its history, then live entries for that session only", async () => {
    const { transport, lastId, events } = await opened();
    expect(transport.sent.at(-1)).toMatchObject({ type: "open_transcript", daemon: "d1", project: "p1", session: "s9" });
    transport.deliver({ id: lastId(), type: "transcript_opened", session: "s9", entries: [entry(1, "hi")] });
    transport.deliver({ type: "transcript_entries", session: "s9", entries: [entry(2, "hello")] });
    transport.deliver({ type: "transcript_entries", session: "other", entries: [entry(3, "no")] });
    expect(events).toEqual([
      { type: "opened", entries: [entry(1, "hi")] },
      { type: "entries", entries: [entry(2, "hello")] },
    ]);
  });

  it("hands over the session's command list with the open, and none from an orchestrator without it (#2351)", async () => {
    const { transport, lastId, events } = await opened();
    const commands = [{ name: "new-skill", kind: "skill" }];
    transport.deliver({ id: lastId(), type: "transcript_opened", session: "s9", entries: [], commands, commands_seq: 3 });
    expect(events).toEqual([{ type: "opened", entries: [], commands, commandsSeq: 3 }]);
  });

  it("hands over later command lists of the open's session and `raw` only (#2351)", async () => {
    const { transport, lastId, events } = await opened();
    const commands = [{ name: "new-skill", kind: "skill" }];
    transport.deliver({ id: lastId(), type: "transcript_opened", session: "s9", entries: [] });
    transport.deliver({ type: "transcript_commands", session: "other", seq: 4, commands });
    transport.deliver({ type: "transcript_commands", session: "s9", seq: 5, commands, raw: true });
    transport.deliver({ type: "transcript_commands", session: "s9", seq: 6, commands });
    expect(events).toEqual([
      { type: "opened", entries: [] },
      { type: "commands", seq: 6, commands },
    ]);
  });

  it("carries the model list and the resolved model on open and in a push (#1737)", async () => {
    const { transport, lastId, events } = await opened();
    transport.deliver({
      id: lastId(),
      type: "transcript_opened",
      session: "s9",
      entries: [],
      models: [{ value: "default", display_name: "Default (recommended)" }, { value: "opus" }],
      resolved_model: "claude-sonnet-5-5",
    });
    transport.deliver({ type: "transcript_models", session: "s9", models: [{ value: "haiku", description: "fast" }], resolved_model: "claude-sonnet-5-6" });
    transport.deliver({ type: "transcript_models", session: "other", models: [{ value: "no" }] });
    expect(events).toEqual([
      { type: "opened", entries: [], models: [{ value: "default", displayName: "Default (recommended)" }, { value: "opus" }], resolvedModel: "claude-sonnet-5-5" },
      { type: "models", models: [{ value: "haiku", description: "fast" }], resolvedModel: "claude-sonnet-5-6" },
    ]);
  });

  // #3001 T012: the turn, the hold and the queue, with the number of the open that sent them.
  it("carries the session's input on open and in a push, each with its open's number (#3001)", async () => {
    const { transport, lastId, events } = await opened();
    const waits = { turn: { phase: "busy", turn: 7, stop: "none" }, hold: false, queue: [{ id: 1, text: "next", pictures: [{ name: "a.png", size: 3 }] }] };
    const held = { turn: { phase: "idle" }, hold: true, queue: [] };
    transport.deliver({ id: lastId(), type: "transcript_opened", session: "s9", entries: [], stream: 4, input: waits });
    transport.deliver({ type: "session_input", session: "s9", stream: 4, input: held });
    transport.deliver({ type: "session_input", session: "other", stream: 4, input: held });
    expect(events).toEqual([
      { type: "opened", entries: [], stream: 4, input: waits },
      { type: "input", stream: 4, input: held },
    ]);
  });

  it("passes a refusal on with its reason", async () => {
    const { transport, lastId, events } = await opened();
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "not_authorized", message: "no" });
    transport.deliver({ type: "transcript_reset", session: "s9" });
    expect(events).toEqual([{ type: "refused", code: "refused", reason: "not_authorized" }]);
  });

  it("passes a reset on", async () => {
    const { transport, lastId, events } = await opened();
    transport.deliver({ id: lastId(), type: "transcript_opened", session: "s9", entries: [] });
    transport.deliver({ type: "transcript_reset", session: "s9" });
    expect(events.at(-1)).toEqual({ type: "reset" });
  });

  it("forgets a refused transcript: no close is sent for it, and a drop does not reach it", async () => {
    const { transport, lastId, events, handle } = await opened();
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "not_structured", message: "no" });
    const sent = transport.sent.length;
    handle.close();
    expect(transport.sent).toHaveLength(sent);
    transport.drop();
    expect(events).toEqual([{ type: "refused", code: "refused", reason: "not_structured" }]);
  });

  it("a refusal without a reason carries only its code", async () => {
    const { transport, lastId, events } = await opened();
    transport.deliver({ id: lastId(), type: "error", code: "terminal_not_supported", message: "no" });
    expect(events).toEqual([{ type: "refused", code: "terminal_not_supported" }]);
  });

  it("close sends close_transcript and nothing reaches the handle after it", async () => {
    const { transport, events, handle } = await opened();
    handle.close();
    expect(transport.sent.at(-1)).toMatchObject({ type: "close_transcript", session: "s9" });
    transport.deliver({ type: "transcript_entries", session: "s9", entries: [entry(2, "late")] });
    expect(events).toEqual([]);
  });

  it("ends with disconnected when the socket drops", async () => {
    const { transport, events } = await opened();
    transport.drop();
    expect(events).toEqual([{ type: "disconnected" }]);
  });

  it("closes the transcript when the session leaves the feed", async () => {
    const { transport, events } = await opened();
    transport.deliver({ type: "changes", epoch: 7, changes: [{ seq: 2, kind: "remove", entity: { type: "session", id: "s9" } }] });
    expect(events).toEqual([{ type: "closed" }]);
    expect(transport.sent.at(-1)).toMatchObject({ type: "close_transcript", session: "s9" });
  });

  it("closes the transcript when its daemon goes offline, and only that daemon's", async () => {
    const { transport, events } = await opened();
    transport.deliver({ type: "changes", epoch: 7, changes: [{ seq: 2, kind: "daemon_status", daemon_id: "d2", status: "offline" }] });
    expect(events).toEqual([]);
    transport.deliver({ type: "changes", epoch: 7, changes: [{ seq: 3, kind: "daemon_status", daemon_id: "d1", status: "offline" }] });
    expect(events).toEqual([{ type: "closed" }]);
  });

  it("sends a prompt and resolves on ok, or rejects with the refusal", async () => {
    const { api, transport, lastId } = await connected();
    const sent = api.sendPrompt({ daemon: d1, session: s9 }, "fix the test");
    expect(transport.sent.at(-1)).toMatchObject({ type: "send_prompt", daemon: "d1", session: "s9", text: "fix the test" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(sent).resolves.toBeUndefined();
    const refused = api.sendPrompt({ daemon: d1, session: s9 }, "again");
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "session_ended", message: "x" });
    await expect(refused).rejects.toEqual(new ApiError("refused", "session_ended"));
  });

  // #2061 T060: pictures go as `images`, and only when there are some.
  it("sends a prompt's pictures as images", async () => {
    const { api, transport, lastId } = await connected();
    const sent = api.sendPrompt({ daemon: d1, session: s9 }, "look", [{ name: "a.png", data: "iVBORw==" }]);
    expect(transport.sent.at(-1)).toMatchObject({ type: "send_prompt", text: "look", images: [{ name: "a.png", data: "iVBORw==" }] });
    transport.deliver({ id: lastId(), type: "ok" });
    await sent;
    void api.sendPrompt({ daemon: d1, session: s9 }, "plain", []);
    expect(transport.sent.at(-1)).not.toHaveProperty("images");
  });

  it("creates a structured session when asked", async () => {
    const { api, transport, lastId } = await connected();
    const where = { daemon: d1, project: projectId("p1"), location: locationId("l1") };
    const made = api.createSession(where, { provider: "claude_code" }, { structured: true });
    expect(transport.sent.at(-1)).toMatchObject({ type: "create_session", kind: { provider: "claude_code" }, structured: true });
    transport.deliver({ id: lastId(), type: "session_created", session: "s9" });
    await expect(made).resolves.toBe("s9");
  });

  // #2061 T057: permission prompts and the effort.
  it("delivers the open's prompts and the prompt pushes of that session only", async () => {
    const { transport, lastId, events } = await opened();
    const prompt = { id: 7, tool_use_id: "toolu_1", tool_name: "Bash", input_preview: "{}", ask: { kind: "tool" } };
    transport.deliver({ id: lastId(), type: "transcript_opened", session: "s9", entries: [], prompts: [prompt] });
    transport.deliver({ type: "permission_requested", session: "s9", prompt: { ...prompt, id: 8 } });
    transport.deliver({ type: "permission_requested", session: "other", prompt });
    transport.deliver({ type: "permission_resolved", session: "s9", prompt: 7, tool_use_id: "toolu_1", resolution: "allowed" });
    expect(events).toEqual([
      { type: "opened", entries: [], prompts: [prompt] },
      { type: "permission_requested", prompt: { ...prompt, id: 8 } },
      { type: "permission_resolved", prompt: 7, resolution: "allowed" },
    ]);
  });

  it("answers a prompt and sets the effort, each resolving on ok", async () => {
    const { api, transport, lastId } = await connected();
    const answered = api.answerPermission({ daemon: d1, session: s9 }, 7, { kind: "deny", message: "no" });
    expect(transport.sent.at(-1)).toMatchObject({ type: "answer_permission", daemon: "d1", session: "s9", prompt: 7, choice: { kind: "deny", message: "no" } });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(answered).resolves.toBeUndefined();
    const set = api.setEffort({ daemon: d1, session: s9 }, "high");
    expect(transport.sent.at(-1)).toMatchObject({ type: "set_effort", effort: "high" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(set).resolves.toBeUndefined();
    const cleared = api.setEffort({ daemon: d1, session: s9 }, null);
    expect(transport.sent.at(-1)).not.toHaveProperty("effort");
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "invalid_effort", message: "x" });
    await expect(cleared).rejects.toEqual(new ApiError("refused", "invalid_effort"));
  });

  it("sets the model, or the default with no model key (#2344 FR-009)", async () => {
    const { api, transport, lastId } = await connected();
    const set = api.setModel({ daemon: d1, session: s9 }, "opus");
    expect(transport.sent.at(-1)).toMatchObject({ type: "set_model", daemon: "d1", session: "s9", model: "opus" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(set).resolves.toBeUndefined();
    const cleared = api.setModel({ daemon: d1, session: s9 }, null);
    expect(transport.sent.at(-1)).toMatchObject({ type: "set_model", daemon: "d1", session: "s9" });
    expect(transport.sent.at(-1)).not.toHaveProperty("model");
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "invalid_model", message: "x" });
    await expect(cleared).rejects.toEqual(new ApiError("refused", "invalid_model"));
  });
});

describe("RealOrchestratorApi turn and queue (#3001)", () => {
  const at = { daemon: d1, session: s9 };
  type Api = Awaited<ReturnType<typeof connected>>["api"];
  const cases: [string, (api: Api) => Promise<void>, object][] = [
    ["stop_turn", (api) => api.stopTurn(at, 7), { turn: 7 }],
    ["stop_session", (api) => api.stopSession(at), {}],
    ["edit_queued", (api) => api.editQueued(at, 4, { text: "new", keep: [1], pictures: 2 }), { entry: 4, text: "new", keep: [1], pictures: 2 }],
    ["remove_queued", (api) => api.removeQueued(at, 4), { entry: 4 }],
    ["release_queue", (api) => api.releaseQueue(at), {}],
    ["send_now", (api) => api.sendNow(at, [4, 6]), { entries: [4, 6] }],
  ];

  it.each(cases)("%s resolves on ok and rejects with the refusal", async (type, ask, fields) => {
    const { api, transport, lastId } = await connected();
    const done = ask(api);
    expect(transport.sent.at(-1)).toEqual({ id: lastId(), type, daemon: "d1", session: "s9", ...fields });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(done).resolves.toBeUndefined();
    const refused = ask(api);
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "queue_gone", message: "x" });
    await expect(refused).rejects.toEqual(new ApiError("refused", "queue_gone"));
    const odd = ask(api);
    transport.deliver({ id: lastId(), type: "queued_taken", text: "", images: [] });
    await expect(odd).rejects.toEqual(new ApiError("internal"));
  });

  it("takes a message back with its pictures", async () => {
    const { api, transport, lastId } = await connected();
    const taken = api.takeQueued(at, 4);
    expect(transport.sent.at(-1)).toMatchObject({ type: "take_queued", daemon: "d1", session: "s9", entry: 4 });
    const images = [{ name: "a.png", data: "iVBORw==" }];
    transport.deliver({ id: lastId(), type: "queued_taken", text: "later", images });
    await expect(taken).resolves.toEqual({ text: "later", images });
    const refused = api.takeQueued(at, 4);
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "queue_gone", message: "x" });
    await expect(refused).rejects.toEqual(new ApiError("refused", "queue_gone"));
  });

  it("waits longer for a message with its pictures than for another answer", async () => {
    const { api, transport, clock, lastId } = await connected();
    const taken = api.takeQueued(at, 4);
    const id = lastId();
    clock.advance(30_000);
    transport.deliver({ id, type: "queued_taken", text: "later", images: [] });
    await expect(taken).resolves.toEqual({ text: "later", images: [] });
  });

  it("reads a permission request's whole input", async () => {
    const { api, transport, lastId } = await connected();
    const read = api.readPermissionInput(at, 7);
    expect(transport.sent.at(-1)).toMatchObject({ type: "read_permission_input", daemon: "d1", session: "s9", prompt: 7 });
    transport.deliver({ id: lastId(), type: "permission_input", text: "{}" });
    await expect(read).resolves.toBe("{}");
    const closed = api.readPermissionInput(at, 7);
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "prompt_closed", message: "x" });
    await expect(closed).rejects.toEqual(new ApiError("refused", "prompt_closed"));
  });
});

describe("RealOrchestratorApi report_view (#2061 M5g1)", () => {
  it("reports the session in view, or none, each resolving on ok", async () => {
    const { api, transport, lastId } = await connected();
    const seen = api.reportView({ daemon: d1, session: s9 });
    expect(transport.sent.at(-1)).toMatchObject({ type: "report_view", daemon: "d1", session: "s9" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(seen).resolves.toBeUndefined();
    const none = api.reportView(null);
    expect(transport.sent.at(-1)).toMatchObject({ type: "report_view" });
    expect(transport.sent.at(-1)).not.toHaveProperty("session");
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(none).resolves.toBeUndefined();
    const refused = api.reportView({ daemon: d1, session: s9 });
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "daemon_offline", message: "x" });
    await expect(refused).rejects.toEqual(new ApiError("refused", "daemon_offline"));
  });
});
