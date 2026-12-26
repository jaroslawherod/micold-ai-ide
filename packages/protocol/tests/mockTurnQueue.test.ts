// #3001: the mock's turn and queue, as the orchestrator does them, for the browser specs.
import { ApiError, type SessionInputView, type TranscriptEvent } from "../src/api";
import { createMockApi } from "../src/mock";
import { daemonId, projectId, sessionId } from "../src/types";

const session = sessionId("d1-p1-l1-s1");
const ref = { daemon: daemonId("d1"), project: projectId("d1-p1"), session };

async function open(input?: SessionInputView) {
  const { api, control } = createMockApi();
  if (input) control.setSessionInput(session, input);
  const events: TranscriptEvent[] = [];
  api.orchestrator.openTranscript(ref).onEvent((e) => events.push(e));
  await settle();
  const input_ = () => {
    let last: SessionInputView | undefined;
    for (const e of events) if (e.type === "opened" || e.type === "input") last = e.input ?? last;
    return last!;
  };
  const entries = () => events.flatMap((e) => (e.type === "entries" ? e.entries : []));
  return { o: api.orchestrator, control, events, input: input_, entries };
}
const settle = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
};
const waits = (id: number, text: string, ...names: string[]) => ({ id, text, pictures: names.map((name) => ({ name, size: 3 })) });
const busy = (...queue: ReturnType<typeof waits>[]): SessionInputView => ({ turn: { phase: "busy", turn: 7, stop: "none" }, hold: false, queue });
const gone = new ApiError("refused", "queue_gone");

describe("mock turn and queue", () => {
  it("queues a prompt behind a turn, stops the turn and puts the queue on hold", async () => {
    const m = await open(busy());
    await m.o.sendPrompt(ref, "next");
    expect(m.input().queue.map((q) => q.text)).toEqual(["next"]);
    await m.o.stopTurn(ref, 6);
    expect(m.input().turn).toEqual({ phase: "busy", turn: 7, stop: "none" });
    await m.o.stopTurn(ref, 7);
    await settle();
    expect(m.input()).toMatchObject({ turn: { phase: "idle" }, hold: true, queue: [{ text: "next" }] });
    expect(m.entries().at(-1)).toMatchObject({ interrupted: true, turn_end: true, text: "" });
    await m.o.releaseQueue(ref);
    await settle();
    expect(m.input()).toMatchObject({ hold: false, queue: [] });
    expect(m.entries().some((e) => e.role === "user" && e.text === "next")).toBe(true);
  });

  it("leaves a stop overdue when told to, and stops the session with its queue kept", async () => {
    const m = await open(busy(waits(1, "next")));
    m.control.ignoreStops();
    await m.o.stopTurn(ref, 7);
    expect(m.input().turn).toMatchObject({ stop: "asked" });
    m.control.setSessionInput(session, { ...m.input(), turn: { phase: "busy", turn: 7, stop: "overdue" } });
    await m.o.stopSession(ref);
    expect(m.input()).toMatchObject({ turn: { phase: "not_running" }, hold: true, queue: [{ text: "next" }] });
  });

  it("edits, takes and removes a waiting message, and refuses one that is gone", async () => {
    const m = await open(busy(waits(1, "a", "x.png", "y.png"), waits(2, "b")));
    await expect(m.o.editQueued(ref, 1, { text: "n", keep: [], pictures: 1 })).rejects.toEqual(new ApiError("refused", "queue_pictures_changed"));
    await m.o.editQueued(ref, 1, { text: "n", keep: [1], pictures: 2 });
    expect(m.input().queue[0]).toEqual(waits(1, "n", "y.png"));
    await expect(m.o.takeQueued(ref, 1)).resolves.toMatchObject({ text: "n", images: [{ name: "y.png" }] });
    await m.o.removeQueued(ref, 2);
    expect(m.input().queue).toEqual([]);
    await expect(m.o.removeQueued(ref, 2)).rejects.toEqual(gone);
    await expect(m.o.takeQueued(ref, 2)).rejects.toEqual(gone);
    await expect(m.o.editQueued(ref, 2, { text: "n", keep: [], pictures: 0 })).rejects.toEqual(gone);
  });

  it("asks permission with a cut input and reads it whole until it is answered", async () => {
    const m = await open();
    const whole = `{"command":"${"x".repeat(200)} the end"}`;
    const id = m.control.askPermission(session, { tool: "Bash", input: whole, cutAt: 20 });
    const asked = m.events.find((e) => e.type === "permission_requested");
    expect(asked).toMatchObject({ prompt: { id, input_truncated: true, input_preview: whole.slice(0, 20) } });
    await expect(m.o.readPermissionInput(ref, id)).resolves.toBe(whole);
    await m.o.answerPermission(ref, id, { kind: "allow" });
    await expect(m.o.readPermissionInput(ref, id)).rejects.toEqual(new ApiError("refused", "prompt_closed"));
  });
});
