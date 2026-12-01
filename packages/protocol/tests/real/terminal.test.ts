// #2061 T020: session control and the terminal handle of the real client, over a fake socket.
import { ApiError, type TerminalEvent } from "../../src/api";
import { RealOrchestratorApi } from "../../src/real/RealOrchestratorApi";
import { decodeBase64, encodeBase64 } from "../../src/terminalBytes";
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

const text = (s: string) => new TextEncoder().encode(s);
const d1 = daemonId("d1");
const s9 = sessionId("s9");

describe("RealOrchestratorApi session control (#2061)", () => {
  it("lists a daemon's providers", async () => {
    const { api, transport, lastId } = await connected();
    const rows = api.listProviders(d1);
    expect(transport.sent.at(-1)).toMatchObject({ type: "list_providers", daemon: "d1" });
    transport.deliver({ id: lastId(), type: "providers", rows: ["claude_code", "codex"] });
    await expect(rows).resolves.toEqual(["claude_code", "codex"]);
  });

  it("creates a terminal or a provider session and returns its id", async () => {
    const { api, transport, lastId } = await connected();
    const where = { daemon: d1, project: projectId("p1"), location: locationId("l1") };
    const term = api.createSession(where, "terminal");
    expect(transport.sent.at(-1)).toMatchObject({ type: "create_session", daemon: "d1", project: "p1", location: "l1", kind: "terminal" });
    transport.deliver({ id: lastId(), type: "session_created", session: "s9" });
    await expect(term).resolves.toBe("s9");
    const agent = api.createSession(where, { provider: "codex" });
    expect(transport.sent.at(-1)).toMatchObject({ kind: { provider: "codex" } });
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "not_found", message: "x" });
    await expect(agent).rejects.toEqual(new ApiError("refused", "not_found"));
    await expect(agent).rejects.toMatchObject({ reason: "not_found" });
  });

  it("ends a session", async () => {
    const { api, transport, lastId } = await connected();
    const ended = api.endSession({ daemon: d1, session: s9 });
    expect(transport.sent.at(-1)).toMatchObject({ type: "end_session", daemon: "d1", session: "s9" });
    transport.deliver({ id: lastId(), type: "ok" });
    await expect(ended).resolves.toBeUndefined();
  });
});

describe("RealOrchestratorApi terminal handle (#2061)", () => {
  it("opens from a position and delivers this session's events only, decoded", async () => {
    const { api, transport, lastId } = await connected();
    const handle = api.openTerminal({ daemon: d1, session: s9 }, { epoch: 3, pos: 1200 });
    expect(transport.sent.at(-1)).toMatchObject({ type: "open_terminal", daemon: "d1", session: "s9", from: { epoch: 3, pos: 1200 } });
    const events: TerminalEvent[] = [];
    handle.onOutput((e) => events.push(e));
    transport.deliver({ id: lastId(), type: "terminal_opened", session: "s9", epoch: 3, start: 0, pos: 1200 });
    transport.deliver({ type: "terminal_output", session: "s9", epoch: 3, pos: 1200, data: encodeBase64(text("hello\r\n")) });
    transport.deliver({ type: "terminal_output", session: "other", epoch: 1, pos: 0, data: "eA==" });
    transport.deliver({ type: "terminal_gap", session: "s9", epoch: 3, from: 1207, to: 5000 });
    transport.deliver({ type: "terminal_reset", session: "s9", epoch: 4, pos: 0 });
    transport.deliver({ type: "terminal_ended", session: "s9", exit_status: 2 });
    expect(events).toEqual([
      { type: "opened", epoch: 3, start: 0, pos: 1200 },
      { type: "output", epoch: 3, pos: 1200, data: text("hello\r\n") },
      { type: "gap", epoch: 3, from: 1207, to: 5000 },
      { type: "reset", epoch: 4, pos: 0 },
      { type: "ended", exitStatus: 2 },
    ]);
  });

  it("opens without from to replay everything", async () => {
    const { api, transport } = await connected();
    api.openTerminal({ daemon: d1, session: s9 });
    expect(transport.sent.at(-1)).not.toHaveProperty("from");
  });

  it("writes base64 input with the caller's serial, resizes and closes", async () => {
    const { api, transport } = await connected();
    const handle = api.openTerminal({ daemon: d1, session: s9 });
    handle.write(text("echo hi\r"), 17);
    expect(transport.sent.at(-1)).toMatchObject({ type: "terminal_input", session: "s9", serial: 17, data: "ZWNobyBoaQ0=" });
    handle.resize(120, 40);
    expect(transport.sent.at(-1)).toMatchObject({ type: "terminal_resize", session: "s9", cols: 120, rows: 40 });
    const events: TerminalEvent[] = [];
    handle.onOutput((e) => events.push(e));
    handle.close();
    expect(transport.sent.at(-1)).toMatchObject({ type: "close_terminal", session: "s9" });
    transport.deliver({ type: "terminal_output", session: "s9", epoch: 3, pos: 0, data: "eA==" });
    expect(events).toEqual([]);
  });

  it("reports a refused input with its reason, and the socket loss as disconnected", async () => {
    const { api, transport, lastId } = await connected();
    const handle = api.openTerminal({ daemon: d1, session: s9 });
    const events: TerminalEvent[] = [];
    handle.onOutput((e) => events.push(e));
    handle.write(text("x"), 1);
    transport.deliver({ id: lastId(), type: "error", code: "refused", reason: "session_ended", message: "x" });
    transport.drop();
    expect(events).toEqual([{ type: "refused", reason: "session_ended" }, { type: "disconnected" }]);
  });
});

describe("a second stream for one session", () => {
  it("ends the first with disconnected and routes to the second only", async () => {
    const { api, transport } = await connected();
    const first: TerminalEvent[] = [];
    const second: TerminalEvent[] = [];
    api.openTerminal({ daemon: d1, session: s9 }).onOutput((e) => first.push(e));
    api.openTerminal({ daemon: d1, session: s9 }).onOutput((e) => second.push(e));
    transport.deliver({ type: "terminal_ended", session: "s9", exit_status: 0 });
    expect(first).toEqual([{ type: "disconnected" }]);
    expect(second).toEqual([{ type: "ended", exitStatus: 0 }]);
  });
});

describe("terminal bytes", () => {
  it("round-trips any byte through standard base64", () => {
    const all = Uint8Array.from({ length: 256 }, (_, i) => i);
    expect(decodeBase64(encodeBase64(all))).toEqual(all);
    expect(encodeBase64(text("hello\r\n"))).toBe("aGVsbG8NCg==");
  });
});
