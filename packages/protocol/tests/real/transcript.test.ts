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

  it("creates a structured session when asked", async () => {
    const { api, transport, lastId } = await connected();
    const where = { daemon: d1, project: projectId("p1"), location: locationId("l1") };
    const made = api.createSession(where, { provider: "claude_code" }, { structured: true });
    expect(transport.sent.at(-1)).toMatchObject({ type: "create_session", kind: { provider: "claude_code" }, structured: true });
    transport.deliver({ id: lastId(), type: "session_created", session: "s9" });
    await expect(made).resolves.toBe("s9");
  });
});
