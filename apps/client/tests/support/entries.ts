// Content entry fixtures for the transcript tests.
import type { ContentEntry } from "@micold/protocol";

const under = (parent?: string) => (parent ? { parent_tool_use_id: parent } : {});

/** A status line: a notice such as an unreadable line. */
export const status = (seq: number, usage?: ContentEntry["usage"]): ContentEntry => ({ seq, role: "system", kind: "status", text: "done", ...(usage ? { usage } : {}) });
/** A turn outcome, with no usage reported. */
export const outcome = (seq: number): ContentEntry => ({ ...status(seq), turn_end: true });
/** The CLI exited mid-turn: a turn outcome with no result (2198 FR-010). */
export const exited = (seq: number): ContentEntry => ({ seq, role: "system", kind: "status", text: "", turn_end: true, cli_exited: true });
/** The model's prose, in run `parent` when given. */
export const said = (seq: number, text: string, parent?: string): ContentEntry => ({ seq, role: "assistant", kind: "text", text, ...under(parent) });
/** A tool call `id`, in run `parent` when given. */
export const call = (seq: number, id: string, text: string, parent?: string): ContentEntry => ({ seq, role: "assistant", kind: "tool_call", text, tool_use_id: id, ...under(parent) });
/** A result the agent marked as an error, such as a refused call (#2232 FR-002). */
export const failedResult = (seq: number, id: string, text: string): ContentEntry => ({ seq, role: "system", kind: "tool_result", text, tool_use_id: id, is_error: true });
/** The result of call `id`, in run `parent` when given. */
export const result = (seq: number, id: string, text: string, parent?: string): ContentEntry => ({ seq, role: "system", kind: "tool_result", text, tool_use_id: id, ...under(parent) });
