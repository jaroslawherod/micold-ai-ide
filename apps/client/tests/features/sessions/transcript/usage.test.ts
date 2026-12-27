// 2296 T014 (FR-004): the header's tool call and subagent counts.
import type { ContentEntry } from "@micold/protocol";
import { activityOf } from "../../../../src/features/sessions/transcript/usage";

const call = (seq: number, id: string | null, text = 'Bash {"command":"ls"}'): ContentEntry => ({ seq, role: "assistant", kind: "tool_call", text, tool_use_id: id });

describe("activityOf", () => {
  it("is zero for no entries", () => expect(activityOf([])).toEqual({ toolCalls: 0, subagents: 0 }));
  it("counts distinct tool-use ids, not repeated call blocks", () => {
    expect(activityOf([call(1, "a"), call(2, "a"), call(3, "b"), call(4, null)]).toolCalls).toBe(2);
  });
  it("counts subagent runs, nested ones too, as tool calls as well", () => {
    const agent = (seq: number, id: string) => call(seq, id, 'Task {"subagent_type":"Explore","description":"d"}');
    expect(activityOf([agent(1, "r1"), agent(2, "r2"), call(3, "c")])).toEqual({ toolCalls: 3, subagents: 2 });
  });
});
