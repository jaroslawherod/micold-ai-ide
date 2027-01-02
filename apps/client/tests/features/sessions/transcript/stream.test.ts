// The transcript stream's pure merge (#2061 T051, contracts/structured-ws.md): history on open,
// live entries in `seq` order with repeats dropped, and a clean start on reset and reconnect.
import type { ContentEntry, PermissionPrompt, SessionCommand, TranscriptEvent } from "@micold/protocol";
import { initialTranscript, onTranscriptEvent, reopenTranscript } from "../../../../src/features/sessions/transcript/stream";

const entry = (seq: number, text = `e${seq}`): ContentEntry => ({ seq, role: "assistant", kind: "text", text });
const texts = (s: { entries: ContentEntry[] }) => s.entries.map((e) => e.text);
const prompt = (id: number): PermissionPrompt => ({ id, tool_use_id: `toolu_${id}`, tool_name: "Bash", input_preview: "{}", ask: { kind: "tool" } });
const held = (s: { prompts: { prompt: PermissionPrompt; resolution: string | null }[] }) => s.prompts.map((h) => [h.prompt.id, h.resolution]);

describe("transcript stream", () => {
  it("starts opening and empty", () => {
    expect(initialTranscript()).toEqual({ entries: [], earlier: null, connection: "opening", refused: null, early: [], prompts: [], earlyPrompts: [], earlyResolutions: [], models: [], resolvedModel: undefined, earlyModels: null, input: null, stream: null, earlyInputs: [], commands: null, earlyCommands: null });
  });

  it("takes the history on open, then appends live entries by seq", () => {
    let s = onTranscriptEvent(initialTranscript(), { type: "opened", entries: [entry(1), entry(2)] }).state;
    expect(s.connection).toBe("live");
    s = onTranscriptEvent(s, { type: "entries", entries: [entry(3)] }).state;
    expect(texts(s)).toEqual(["e1", "e2", "e3"]);
  });

  it("drops an entry whose seq it already holds, and keeps seq order", () => {
    let s = onTranscriptEvent(initialTranscript(), { type: "opened", entries: [entry(1), entry(2)] }).state;
    s = onTranscriptEvent(s, { type: "entries", entries: [entry(2, "again"), entry(4), entry(3)] }).state;
    expect(texts(s)).toEqual(["e1", "e2", "e3", "e4"]);
  });

  it("keeps live entries that arrive before the history, and merges them once it comes", () => {
    let s = onTranscriptEvent(initialTranscript(), { type: "entries", entries: [entry(5)] }).state;
    expect(s.entries).toEqual([]);
    s = onTranscriptEvent(s, { type: "opened", entries: [entry(3), entry(4), entry(5)] }).state;
    expect(texts(s)).toEqual(["e3", "e4", "e5"]);
    expect(s.early).toEqual([]);
  });

  it("drops early entries that do not continue the history (left over from an earlier relay)", () => {
    let s = onTranscriptEvent(initialTranscript(), { type: "entries", entries: [entry(41), entry(42)] }).state;
    s = onTranscriptEvent(s, { type: "opened", entries: [entry(1), entry(2)] }).state;
    expect(texts(s)).toEqual(["e1", "e2"]);
  });

  it("takes no entries while disconnected", () => {
    let s = onTranscriptEvent(initialTranscript(), { type: "opened", entries: [entry(1)] }).state;
    s = onTranscriptEvent(s, { type: "disconnected" }).state;
    expect(onTranscriptEvent(s, { type: "entries", entries: [entry(2)] }).state).toBe(s);
  });

  it("on reset drops what it holds and asks to open again", () => {
    const s = onTranscriptEvent(initialTranscript(), { type: "opened", entries: [entry(1)] }).state;
    const step = onTranscriptEvent(s, { type: "reset" });
    expect(step.reopen).toBe(true);
    expect(step.state).toEqual(initialTranscript());
  });

  it("keeps the entries while disconnected; the history on reconnect replaces them", () => {
    let s = onTranscriptEvent(initialTranscript(), { type: "opened", entries: [entry(1), entry(2)] }).state;
    s = onTranscriptEvent(s, { type: "disconnected" }).state;
    expect(s.connection).toBe("disconnected");
    expect(texts(s)).toEqual(["e1", "e2"]);
    s = reopenTranscript(s);
    expect(s.connection).toBe("opening");
    // A new relay numbers from 1 again: the history is the whole transcript.
    s = onTranscriptEvent(s, { type: "opened", entries: [entry(1, "a"), entry(2, "b"), entry(3, "c")] }).state;
    expect(texts(s)).toEqual(["a", "b", "c"]);
  });

  it("records a refusal and a close, and takes nothing after a close", () => {
    const refused = onTranscriptEvent(initialTranscript(), { type: "refused", code: "refused", reason: "not_authorized" }).state;
    expect(refused).toMatchObject({ connection: "refused", refused: { code: "refused", reason: "not_authorized" } });
    let s = onTranscriptEvent(initialTranscript(), { type: "opened", entries: [entry(1)] }).state;
    s = onTranscriptEvent(s, { type: "closed" }).state;
    expect(s.connection).toBe("closed");
    expect(onTranscriptEvent(s, { type: "entries", entries: [entry(2)] }).state).toBe(s);
  });

  // #2061 T057: permission prompts.
  it("holds the open's pending prompts, adds a pushed one once, and marks a resolved one", () => {
    let s = onTranscriptEvent(initialTranscript(), { type: "opened", entries: [], prompts: [prompt(1)] }).state;
    s = onTranscriptEvent(s, { type: "permission_requested", prompt: prompt(2) }).state;
    s = onTranscriptEvent(s, { type: "permission_requested", prompt: prompt(2) }).state;
    s = onTranscriptEvent(s, { type: "permission_resolved", prompt: 1, resolution: "allowed" }).state;
    expect(held(s)).toEqual([
      [1, "allowed"],
      [2, null],
    ]);
    const unknown = onTranscriptEvent(s, { type: "permission_resolved", prompt: 9, resolution: "denied" }).state;
    expect(unknown).toBe(s);
  });

  it("applies prompt pushes that come before the history over its list", () => {
    let s = onTranscriptEvent(initialTranscript(), { type: "permission_requested", prompt: prompt(2) }).state;
    s = onTranscriptEvent(s, { type: "permission_resolved", prompt: 1, resolution: "withdrawn" }).state;
    expect(s.prompts).toEqual([]);
    s = onTranscriptEvent(s, { type: "opened", entries: [], prompts: [prompt(1)] }).state;
    expect(held(s)).toEqual([
      [1, "withdrawn"],
      [2, null],
    ]);
    expect(s.earlyPrompts).toEqual([]);
    expect(s.earlyResolutions).toEqual([]);
  });

  it("drops its prompts on reset, and ignores prompt pushes while disconnected", () => {
    let s = onTranscriptEvent(initialTranscript(), { type: "opened", entries: [], prompts: [prompt(1)] }).state;
    expect(onTranscriptEvent(s, { type: "reset" }).state.prompts).toEqual([]);
    s = onTranscriptEvent(s, { type: "disconnected" }).state;
    expect(onTranscriptEvent(s, { type: "permission_requested", prompt: prompt(2) }).state).toBe(s);
  });

  it("holds the model list and resolved model, a push replaces them, a reset drops them (#1737)", () => {
    let s = onTranscriptEvent(initialTranscript(), { type: "opened", entries: [], models: [{ value: "opus" }], resolvedModel: "claude-opus-5-5" }).state;
    expect([s.models, s.resolvedModel]).toEqual([[{ value: "opus" }], "claude-opus-5-5"]);
    s = onTranscriptEvent(s, { type: "models", models: [{ value: "sonnet" }], resolvedModel: "claude-sonnet-5-6" }).state;
    expect([s.models, s.resolvedModel]).toEqual([[{ value: "sonnet" }], "claude-sonnet-5-6"]);
    s = onTranscriptEvent(s, { type: "reset" }).state;
    expect([s.models, s.resolvedModel]).toEqual([[], undefined]);
  });

  it("applies a model push that came before the history over it", () => {
    let s = onTranscriptEvent(initialTranscript(), { type: "models", models: [{ value: "haiku" }], resolvedModel: "claude-haiku-5-5" }).state;
    s = onTranscriptEvent(s, { type: "opened", entries: [], models: [{ value: "opus" }], resolvedModel: "claude-opus-5-5" }).state;
    expect([s.models, s.resolvedModel]).toEqual([[{ value: "haiku" }], "claude-haiku-5-5"]);
  });
});

describe("the session's command list (#2351)", () => {
  const list = (name: string): SessionCommand[] => [{ name, kind: "skill" }];
  const push = (seq: number, name: string): TranscriptEvent => ({ type: "commands", seq, commands: list(name) });
  const open = (commands?: { seq: number; name: string }): TranscriptEvent => ({ type: "opened", entries: [], ...(commands ? { commands: list(commands.name), commandsSeq: commands.seq } : {}) });
  const run = (...events: TranscriptEvent[]) => events.reduce((s, e) => onTranscriptEvent(s, e).state, initialTranscript());

  it("takes the open's list, and null without one", () => {
    expect(run(open({ seq: 3, name: "a" })).commands).toEqual({ seq: 3, list: list("a") });
    expect(run(open()).commands).toBeNull();
  });
  it("takes a push only when it is newer", () => {
    expect(run(open(), push(2, "b")).commands).toEqual({ seq: 2, list: list("b") });
    expect(run(open({ seq: 3, name: "a" }), push(3, "b"), push(2, "c")).commands).toEqual({ seq: 3, list: list("a") });
  });
  it("holds the newest push that comes before the open", () => {
    expect(run(push(5, "b"), push(4, "c"), open({ seq: 3, name: "a" })).commands).toEqual({ seq: 5, list: list("b") });
    expect(run(push(2, "b"), open({ seq: 3, name: "a" })).commands).toEqual({ seq: 3, list: list("a") });
    expect(run(push(2, "b"), open()).commands).toEqual({ seq: 2, list: list("b") });
  });
  it("is kept over a reset and a disconnect, and replaced by the next open whatever its seq", () => {
    for (const lost of [{ type: "reset" }, { type: "disconnected" }] as const) {
      const held = run(open({ seq: 9, name: "a" }), lost);
      expect(held.commands).toEqual({ seq: 9, list: list("a") });
      expect(onTranscriptEvent(reopenTranscript(held), open({ seq: 1, name: "b" })).state.commands).toEqual({ seq: 1, list: list("b") });
    }
  });
});
