// 2296 T002 (FR-002, FR-003): a call and its result are one card, joined by tool_use_id.
import type { ContentEntry } from "@micold/protocol";
import { inputSummary, parseQuestions, toolCards, toolName } from "../../../../src/features/sessions/transcript/toolCards";

const call = (seq: number, id: string | null, text = 'Bash {"command":"ls"}'): ContentEntry => ({ seq, role: "assistant", kind: "tool_call", text, tool_use_id: id });
const result = (seq: number, id: string | null, extra: Partial<ContentEntry> = {}): ContentEntry => ({ seq, role: "system", kind: "tool_result", text: "out", tool_use_id: id, ...extra });
const text = (seq: number): ContentEntry => ({ seq, role: "assistant", kind: "text", text: "hi" });

describe("toolCards", () => {
  it("joins a call and its result into one done card at the call's place", () => {
    const items = toolCards([call(1, "a"), text(2), result(3, "a")]);
    expect(items.map((i) => i.type)).toEqual(["card", "entry"]);
    const card = items[0]!.type === "card" ? items[0]!.card : null;
    expect(card).toMatchObject({ id: "a", status: "done", seq: 1 });
    expect(card!.calls).toHaveLength(1);
    expect(card!.results).toHaveLength(1);
  });

  it("shows a call with no result as running", () => {
    const [item] = toolCards([call(1, "a")]);
    expect(item).toMatchObject({ type: "card", card: { status: "running", results: [] } });
  });

  it("shows a result with no call as its own card, failed when it is an error", () => {
    const [ok, bad] = toolCards([result(1, "gone"), result(2, "gone2", { is_error: true })]);
    expect(ok).toMatchObject({ type: "card", card: { calls: [], status: "done" } });
    expect(bad).toMatchObject({ type: "card", card: { status: "failed" } });
  });

  it("lets the first call of an id own the card and a repeat join it", () => {
    const items = toolCards([call(1, "a"), call(2, "a"), result(3, "a")]);
    expect(items).toHaveLength(1);
    expect(items[0]).toMatchObject({ card: { seq: 1, status: "done" } });
    expect(items[0]!.type === "card" && items[0]!.card.calls.map((c) => c.seq)).toEqual([1, 2]);
  });

  it("keeps every result of a call, and a failed one fails the card", () => {
    const [item] = toolCards([call(1, "a"), result(2, "a"), result(3, "a", { is_error: true })]);
    expect(item).toMatchObject({ card: { status: "failed" } });
    expect(item!.type === "card" && item!.card.results).toHaveLength(2);
  });

  it("shows a call with no result as no result once a turn outcome follows it (2487: a resumed session)", () => {
    const outcome: ContentEntry = { seq: 3, role: "system", kind: "status", text: "", turn_end: true, cli_exited: true };
    const [item, other] = toolCards([call(1, "a"), text(2), outcome, call(4, "b")]);
    expect(item).toMatchObject({ type: "card", card: { status: "noResult" } });
    expect(other).toMatchObject({ type: "entry" });
    const last = toolCards([call(1, "a"), outcome, call(4, "b")])[2];
    expect(last).toMatchObject({ card: { status: "running" } });
  });

  it("gives a call without an id its own running card", () => {
    expect(toolCards([call(1, null), call(2, null)])).toHaveLength(2);
  });
});

describe("toolName and inputSummary", () => {
  it("reads the name and the main field of the input", () => {
    expect(toolName('Bash {"command":"ls"}')).toBe("Bash");
    expect(toolName("Bash: ls -la")).toBe("Bash");
    expect(inputSummary('Bash {"command":"npm test\\nmore"}')).toBe("npm test");
    expect(inputSummary('Foo {"x":3,"label":"first"}')).toBe("first");
    expect(inputSummary("Bash: ls -la")).toBe("ls -la");
    expect(inputSummary("Bash")).toBe("");
  });
});

const ASK = 'AskUserQuestion {"questions":[{"question":"Keep running?","header":"Run","multiSelect":false,"options":[{"label":"Yes","description":"carry on"},{"label":"No"}]}]}';

describe("AskUserQuestion input (2487)", () => {
  it("reads every question with its header and options", () => {
    expect(parseQuestions(ASK)).toEqual([{ text: "Keep running?", header: "Run", multi_select: false, options: [{ label: "Yes", description: "carry on" }, { label: "No", description: "" }] }]);
    expect(parseQuestions('Bash {"command":"ls"}')).toBeNull();
    expect(parseQuestions('AskUserQuestion {"questions":[]}')).toBeNull();
    expect(parseQuestions("AskUserQuestion {cut")).toBeNull();
  });

  it("summarises the call by its first question, never by the JSON", () => {
    expect(inputSummary(ASK)).toBe("Keep running?");
  });
});
