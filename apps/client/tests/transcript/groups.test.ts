// 2296 T001 (FR-001): runs of consecutive same-role entries; an avatar goes on each assistant run.
import { groupByRole } from "../../src/features/transcript/groups";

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
