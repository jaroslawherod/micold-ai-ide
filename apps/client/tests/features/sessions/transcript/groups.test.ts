// 2296 T001 (FR-001): runs of consecutive same-role entries; an avatar goes on each assistant run.
import type { ContentEntry } from "@micold/protocol";
import { groupByRole, withoutEchoedResult } from "../../../../src/features/sessions/transcript/groups";

describe("groupByRole", () => {
  it("joins consecutive items of one role and starts a group at each change", () => {
    const roles = ["user", "assistant", "assistant", "assistant", "user", "assistant"] as const;
    const groups = groupByRole(roles.map((role, i) => ({ role, i })), (x) => x.role);
    expect(groups.map((g) => [g.role, g.items.map((x) => x.i)])).toEqual([
      ["user", [0]],
      ["assistant", [1, 2, 3]],
      ["user", [4]],
      ["assistant", [5]],
    ]);
  });

  it("gives an empty list no group", () => {
    expect(groupByRole([], () => "user")).toEqual([]);
  });

  it("counts one avatar per assistant group", () => {
    const groups = groupByRole(["assistant", "assistant", "system", "assistant"] as const, (r) => r);
    expect(groups.filter((g) => g.role === "assistant")).toHaveLength(2);
  });
});

describe("withoutEchoedResult (#2350)", () => {
  const text: ContentEntry = { seq: 1, role: "assistant", kind: "text", text: "Hi **you**" };
  const status = (t: string): ContentEntry => ({ seq: 2, role: "system", kind: "status", text: t, turn_end: true });

  it("empties a closing status that repeats the last assistant text, keeping the line", () => {
    expect(withoutEchoedResult([text, status("Hi **you**\n")])[1]).toEqual({ ...status(""), text: "" });
  });

  it("keeps a status with other text", () => {
    expect(withoutEchoedResult([text, status("error_max_turns")])[1]?.text).toBe("error_max_turns");
  });
});
