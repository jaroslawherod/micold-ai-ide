// #2061 T266 (FR-040, D16 item 3): a transcript opened or read with `raw` also carries thinking and
// the CLI lines no other entry shows; the real client asks for them, the mock serves them.
import type { ContentEntry, TranscriptEvent } from "../src/api";
import { createMockApi } from "../src/mock";
import { RealOrchestratorApi } from "../src/real/RealOrchestratorApi";
import { daemonId, projectId, sessionId } from "../src/types";
import { FakeClock, FakeTransport } from "./fakes";

const snapshot = { epoch: 7, seq: 1, daemons: [], projects: [], locations: [], sessions: [] };
const ref = { daemon: daemonId("d1"), project: projectId("p1"), session: sessionId("s9") };

async function real() {
  const transport = new FakeTransport();
  const api = new RealOrchestratorApi(transport, new FakeClock(), { random: () => 1 });
  const snap = api.getSnapshot();
  transport.accept();
  transport.deliver({ id: 1, type: "subscribed", epoch: 7, seq: 1, snapshot });
  await snap;
  return { transport, api };
}

describe("raw events, real client", () => {
  it("asks for raw entries only when told to", async () => {
    const { transport, api } = await real();
    api.openTranscript(ref);
    expect(transport.sent.at(-1)).not.toHaveProperty("raw");
    api.openTranscript(ref, { raw: true });
    expect(transport.sent.at(-1)).toMatchObject({ type: "open_transcript", session: "s9", raw: true });
    void api.readSession(ref, { raw: true }).catch(() => undefined);
    expect(transport.sent.at(-1)).toMatchObject({ type: "read_session", session: "s9", raw: true });
    void api.readSession(ref).catch(() => undefined);
    expect(transport.sent.at(-1)).not.toHaveProperty("raw");
  });
});

const kinds = (entries: ContentEntry[]) => entries.map((e) => [e.seq, e.kind]);

describe("raw events, mock", () => {
  async function structured() {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "structured")!;
    return { mock, where: { ...ref, session: s.id } };
  }

  async function open(raw: boolean) {
    const { mock, where } = await structured();
    const events: TranscriptEvent[] = [];
    mock.api.orchestrator.openTranscript(where, raw ? { raw } : undefined).onEvent((e) => events.push(e));
    await Promise.resolve();
    return { mock, where, events };
  }

  it("leaves thinking and raw lines out by default, numbered as before", async () => {
    const { events } = await open(false);
    const opened = events[0] as Extract<TranscriptEvent, { type: "opened" }>;
    expect(kinds(opened.entries)).toEqual([
      [1, "text"],
      [2, "text"],
    ]);
  });

  it("serves them with raw, numbered from 1, and numbers live entries on", async () => {
    const { mock, where, events } = await open(true);
    const opened = events[0] as Extract<TranscriptEvent, { type: "opened" }>;
    expect(kinds(opened.entries)).toEqual([
      [1, "raw"],
      [2, "text"],
      [3, "thinking"],
      [4, "text"],
    ]);
    expect(opened.entries[0]!.text).toContain('"subtype":"init"');
    await mock.api.orchestrator.sendPrompt(where, "ping");
    await Promise.resolve();
    const live = events.at(-1) as Extract<TranscriptEvent, { type: "entries" }>;
    expect(live.entries.map((e) => e.seq)).toEqual([5, 6, 7]);
  });

  it("reads a session with or without them", async () => {
    const { mock, where } = await structured();
    expect(kinds(await mock.api.orchestrator.readSession(where))).toEqual([
      [1, "text"],
      [2, "text"],
    ]);
    expect((await mock.api.orchestrator.readSession(where, { raw: true })).map((e) => e.kind)).toEqual(["raw", "text", "thinking", "text"]);
  });
});
