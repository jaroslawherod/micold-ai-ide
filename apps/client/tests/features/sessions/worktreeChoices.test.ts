// 2310 T003 (data-model.md): which worktrees a session can go to: live (daemon online and fresh),
// usable (not missing or prunable), and how many sessions each holds.
import { createMockApi } from "@micold/protocol/mock";
import { daemonId, type ConnectionState, type Location, type Snapshot } from "@micold/protocol";
import { createTranslator } from "../../../src/i18n/translator";
import { filterChoices, isUsable, moveSelection, newWorktreeProject, pickerModel, preselection, worktreeChoices, type PickerEntry, type PickerModel } from "../../../src/features/sessions/worktreeChoices";

const connected: ConnectionState = { kind: "connected" };
async function snap(): Promise<Snapshot> {
  return createMockApi().api.orchestrator.getSnapshot();
}
const at = (s: Snapshot, id: string) => worktreeChoices(s, connected).find((c) => c.location.id === id)!;

describe("worktreeChoices", () => {
  it("lists every location whose project is known, with its daemon", async () => {
    const s = await snap();
    const all = worktreeChoices(s, connected);
    expect(all).toHaveLength(s.locations.length);
    expect(at(s, "d1-p2-l3").project.id).toBe("d1-p2");
    expect(at(s, "d1-p2-l3").daemonId).toBe("d1");
  });

  it("skips a location whose project is not listed", async () => {
    const s = await snap();
    const orphan: Location = { ...s.locations[0]!, id: "x-l" as Location["id"], projectId: "nope" as Location["projectId"] };
    expect(worktreeChoices({ ...s, locations: [...s.locations, orphan] }, connected)).toHaveLength(s.locations.length);
  });

  it("is live on an online daemon, and not on an offline or needs-update one", async () => {
    const s = await snap();
    expect(at(s, "d1-p2-l3").live).toBe(true);
    const offline = { ...s, daemons: s.daemons.map((d) => (d.id === daemonId("d1") ? { ...d, status: "offline" as const } : d)) };
    expect(at(offline, "d1-p2-l3").live).toBe(false);
    expect(at(offline, "d2-p1-l4").live).toBe(true);
    const old = { ...s, daemons: s.daemons.map((d) => (d.id === daemonId("d1") ? { ...d, status: "needs-update" as const } : d)) };
    expect(at(old, "d1-p2-l3").live).toBe(false);
  });

  it("is not live while the orchestrator connection is down (stale)", async () => {
    const s = await snap();
    const down: ConnectionState = { kind: "reconnecting" } as ConnectionState;
    expect(worktreeChoices(s, down).some((c) => c.live)).toBe(false);
  });

  it("counts the sessions of each worktree", async () => {
    const s = await snap();
    const withSessions = s.locations.find((l) => s.sessions.some((x) => x.locationId === l.id))!;
    expect(at(s, withSessions.id).sessions).toBe(s.sessions.filter((x) => x.locationId === withSessions.id).length);
    expect(at({ ...s, sessions: [] }, withSessions.id).sessions).toBe(0);
  });

  it("marks a worktree usable unless it is missing or prunable; a locked one is usable", async () => {
    const s = await snap();
    const withStatus = (status: Location["status"]) => ({ ...s, locations: s.locations.map((l) => (l.id === "d1-p2-l3" ? { ...l, status } : l)) });
    expect(at(withStatus(undefined), "d1-p2-l3").usable).toBe(true);
    expect(at(withStatus("locked"), "d1-p2-l3").usable).toBe(true);
    expect(at(withStatus("missing"), "d1-p2-l3").usable).toBe(false);
    expect(at(withStatus("prunable"), "d1-p2-l3").usable).toBe(false);
    expect([isUsable({}), isUsable({ status: "locked" }), isUsable({ status: "missing" })]).toEqual([true, true, false]);
  });
});

// 2310 M2 (T021): the Picker's model: Recent, the preselection chain, groups, filter, pinned, arrows.
const { t } = createTranslator("en");
const ids = (entry: PickerEntry | undefined) => (entry?.kind === "choice" ? entry.choice.location.id : entry?.locationId);
const rowIds = (m: PickerModel) => m.groups.flatMap((g) => g.rows.map(ids));
async function world() {
  const s = await snap();
  const all = worktreeChoices(s, connected);
  const model = (extra: Partial<Parameters<typeof pickerModel>[0]> = {}, choices = all) =>
    pickerModel({ choices, daemons: s.daemons, query: "", t, ...extra });
  const withStatus = (id: string, status: Location["status"]) => worktreeChoices({ ...s, locations: s.locations.map((l) => (l.id === id ? { ...l, status } : l)) }, connected);
  const offline = (d: string) => worktreeChoices({ ...s, daemons: s.daemons.map((x) => (x.id === daemonId(d) ? { ...x, status: "offline" as const } : x)) }, connected);
  return { s, all, model, withStatus, offline };
}

describe("preselection", () => {
  it("is the selected worktree, else the open session's, else the first live usable one", async () => {
    const { all, withStatus, offline } = await world();
    expect(preselection(all, "d1-p1-l3" as never, "d1-p2-l2" as never)).toBe("d1-p1-l3");
    expect(preselection(all, undefined, "d1-p2-l2" as never)).toBe("d1-p2-l2");
    expect(preselection(all, undefined, undefined)).toBe(all[0]!.location.id);
    expect(preselection(withStatus("d1-p1-l3", "missing"), "d1-p1-l3" as never, "d1-p2-l2" as never)).toBe("d1-p2-l2");
    expect(preselection(withStatus("d1-p1-l1", "prunable"), "d1-p1-l1" as never, undefined)).toBe("d1-p1-l2");
    expect(preselection(offline("d1"), "d1-p1-l3" as never, undefined)).toBe("d2-p1-l1");
  });

  it("is nothing when no worktree is live and usable", async () => {
    const { all } = await world();
    expect(preselection(all.map((c) => ({ ...c, usable: false })), undefined, undefined)).toBeUndefined();
    expect(preselection([], undefined, undefined)).toBeUndefined();
  });
});

describe("filterChoices", () => {
  it("matches project, worktree and branch names, ignoring case", async () => {
    const { all } = await world();
    const names = (q: string) => filterChoices(all, q, t).map((c) => c.location.id);
    expect(names("PROJECT-12")).toHaveLength(5);
    expect(names("feature-3")).toHaveLength(6);
    expect(names("feature/3")).toEqual(names("feature-3"));
    expect(names("   ")).toHaveLength(all.length);
    expect(names("zzz")).toEqual([]);
  });

  it("matches the default worktree by its title", async () => {
    const { all } = await world();
    expect(filterChoices(all, "default", t)).toHaveLength(6);
  });
});

describe("pickerModel", () => {
  it("puts the selected worktree in Recent, first, and not again under its project", async () => {
    const { model } = await world();
    const m = model({ picked: "d1-p1-l3" as never, preferred: "d1-p1-l3" as never });
    expect(ids(m.recent)).toBe("d1-p1-l3");
    expect(m.selected).toBe("d1-p1-l3");
    expect(rowIds(m)).not.toContain("d1-p1-l3");
    expect(rowIds(m)).toHaveLength(29);
  });

  it("uses the open session's worktree when none is selected, and has no Recent with neither", async () => {
    const { model } = await world();
    expect(ids(model({ open: "d1-p2-l2" as never }).recent)).toBe("d1-p2-l2");
    expect(model({}).recent).toBeUndefined();
  });

  it("keeps Recent stable while the pick moves", async () => {
    const { model } = await world();
    const m = model({ picked: "d2-p1-l2" as never, preferred: "d1-p1-l3" as never });
    expect(ids(m.recent)).toBe("d1-p1-l3");
    expect(rowIds(m)).toContain("d2-p1-l2");
  });

  it("groups by project in feed order with the daemon's name", async () => {
    const { model } = await world();
    const m = model({});
    expect(m.groups.map((g) => g.project.name).slice(0, 2)).toEqual(["project-11", "project-12"]);
    expect(m.groups[0]!.daemonName).toBe("workstation");
    expect(m.groups.find((g) => g.project.id === "d2-p1")!.daemonName).toBe("build-box");
    expect(m.groups[0]!.rows).toHaveLength(5);
  });

  it("falls back to the project id's daemon id when the daemon is not listed", async () => {
    const { s, all } = await world();
    const m = pickerModel({ choices: all, daemons: s.daemons.filter((d) => d.id !== daemonId("d2")), query: "", t });
    expect(m.groups.find((g) => g.project.id === "d2-p1")!.daemonName).toBe("d2");
  });

  it("lists an unusable worktree with selectable false, and an unusable Recent one in Recent", async () => {
    const { model, withStatus } = await world();
    const choices = withStatus("d1-p1-l3", "missing");
    const m = model({ preferred: "d1-p1-l3" as never }, choices);
    expect(m.recent).toMatchObject({ kind: "choice", selectable: false });
    expect(ids(m.recent)).toBe("d1-p1-l3");
    const other = model({}, choices).groups[0]!.rows.find((r) => ids(r) === "d1-p1-l3");
    expect(other).toMatchObject({ selectable: false });
    expect(model({}).groups[0]!.rows[0]).toMatchObject({ selectable: true });
  });

  it("leaves out worktrees of an offline daemon", async () => {
    const { model, offline } = await world();
    const m = model({}, offline("d2"));
    expect(m.groups.every((g) => g.project.daemonId === "d1")).toBe(true);
    expect(m.empty).toBeUndefined();
  });

  it("filters rows by the query and keeps the selected one listed, in its group or Recent", async () => {
    const { model } = await world();
    const m = model({ picked: "d1-p1-l1" as never, query: "feature/3" });
    expect(rowIds(m)).toContain("d1-p1-l1");
    expect(rowIds(m)).toContain("d1-p2-l3");
    expect(rowIds(m)).not.toContain("d1-p1-l2");
    const r = model({ picked: "d1-p1-l3" as never, preferred: "d1-p1-l3" as never, query: "zzz" });
    expect(ids(r.recent)).toBe("d1-p1-l3");
    expect(r.empty).toBe("no-match");
    expect(model({ preferred: "d1-p1-l3" as never, query: "zzz" }).recent).toBeUndefined();
    expect(model({ preferred: "d1-p1-l3" as never, query: "feature-3" }).recent).toBeDefined();
  });

  it("says why it is empty: no live worktree, none usable, or no match", async () => {
    const { model, all, offline, s } = await world();
    expect(model({}, []).empty).toBe("none");
    expect(model({}, offline("d1").map((c) => ({ ...c, live: false }))).empty).toBe("none");
    expect(model({}, all.map((c) => ({ ...c, usable: false }))).empty).toBe("no-usable");
    expect(model({ query: "zzz" }).empty).toBe("no-match");
    expect(model({ query: "main" }).empty).toBeUndefined();
    expect(s.locations.length).toBe(all.length);
  });

  it("pins the selected worktree when its daemon went offline, in Recent, not selectable", async () => {
    const { model, offline } = await world();
    const m = model({ picked: "d1-p1-l3" as never, preferred: "d1-p1-l3" as never }, offline("d1"));
    expect(m.recent).toMatchObject({ kind: "pinned", locationId: "d1-p1-l3" });
    expect((m.recent as { location?: Location }).location?.id).toBe("d1-p1-l3");
    expect((m.recent as { project?: unknown }).project).toBeDefined();
    expect(m.selected).toBe("d1-p1-l3");
  });

  it("pins a deleted worktree with no project, the pinned row wins over a query, and the Recent worktree returns to its group", async () => {
    const { model, all } = await world();
    const gone = all.filter((c) => c.location.id !== "d1-p1-l3");
    const m = model({ picked: "d1-p1-l3" as never, preferred: "d1-p2-l2" as never, query: "zzz-no-match" }, gone);
    expect(m.recent).toEqual({ kind: "pinned", locationId: "d1-p1-l3" });
    expect(m.empty).toBe("no-match");
    expect(rowIds(model({ picked: "d1-p1-l3" as never, preferred: "d1-p2-l2" as never }, gone))).toContain("d1-p2-l2");
  });

  it("drops the pin once another row is picked", async () => {
    const { model, offline } = await world();
    const m = model({ picked: "d2-p1-l2" as never, preferred: "d1-p1-l3" as never }, offline("d1"));
    expect(m.recent).toBeUndefined();
    expect(m.selected).toBe("d2-p1-l2");
  });
});

describe("moveSelection", () => {
  it("moves through the visible selectable rows in display order, Recent first, wrapping at the ends", async () => {
    const { model } = await world();
    const m = model({ picked: "d1-p1-l3" as never, preferred: "d1-p1-l3" as never });
    expect(moveSelection(m, 1)).toBe("d1-p1-l1");
    expect(moveSelection(m, -1)).toBe("d2-p3-l5");
    const last = model({ picked: "d2-p3-l5" as never });
    expect(moveSelection(last, 1)).toBe("d1-p1-l1");
    expect(moveSelection(model({ picked: "d1-p1-l1" as never }), -1)).toBe("d2-p3-l5");
  });

  it("skips unusable rows and the pinned one, starting from either end when nothing selectable is selected", async () => {
    const { model, withStatus, offline } = await world();
    const m = model({ picked: "d1-p1-l1" as never }, withStatus("d1-p1-l2", "missing"));
    expect(moveSelection(m, 1)).toBe("d1-p1-l3");
    const pinned = model({ picked: "d1-p1-l3" as never }, offline("d1"));
    expect(moveSelection(pinned, 1)).toBe("d2-p1-l1");
    expect(moveSelection(pinned, -1)).toBe("d2-p3-l5");
    expect(moveSelection(model({}), 1)).toBe("d1-p1-l1");
  });

  // A-F6: the selected row the query does not match is listed but is not where Down starts.
  it("goes to the first matching row, not past it, when the selected row does not match the query", async () => {
    const { model } = await world();
    const m = model({ picked: "d1-p1-l3" as never, query: "feature/4" });
    expect(m.selectedMatches).toBe(false);
    expect(moveSelection(m, 1)).toBe(rowIds(m).find((id) => id !== "d1-p1-l3"));
    expect(moveSelection(m, -1)).toBe(rowIds(m).filter((id) => id !== "d1-p1-l3").at(-1));
    expect(model({ picked: "d1-p1-l3" as never, query: "feature-3" }).selectedMatches).toBe(true);
  });

  it("is nothing for an empty list", async () => {
    const { model } = await world();
    expect(moveSelection(model({ query: "zzz" }), 1)).toBeUndefined();
  });
});

describe("Recent and the query", () => {
  // A-F3: Recent is chosen from every live worktree, so typing never swaps it for the open session's.
  it("keeps the Recent worktree while it matches and hides it, not replaces it, when it does not", async () => {
    const { model } = await world();
    const base = { preferred: "d1-p1-l3" as never, open: "d1-p2-l2" as never, picked: "d1-p1-l1" as never };
    expect(ids(model(base).recent)).toBe("d1-p1-l3");
    expect(ids(model({ ...base, query: "feature-3" }).recent)).toBe("d1-p1-l3");
    expect(model({ ...base, query: "feature-2" }).recent).toBeUndefined();
    expect(rowIds(model({ ...base, query: "feature-2" }))).toContain("d1-p2-l2");
  });
});

describe("newWorktreeProject", () => {
  // A-F8: a pinned unavailable pick no longer takes the link away when a Recent candidate is live.
  it("falls back to a live Recent candidate's project when the selected worktree is gone", async () => {
    const { all, offline } = await world();
    const live = offline("d1").filter((c) => c.live);
    expect(newWorktreeProject(live, "d1-p1-l1" as never, [undefined, "d2-p1-l4" as never])?.id).toBe("d2-p1");
    expect(newWorktreeProject(live, "d1-p1-l1" as never, ["d1-p2-l2" as never])).toBeUndefined();
    expect(newWorktreeProject(all, "d1-p2-l3" as never, ["d2-p1-l4" as never])?.id).toBe("d1-p2");
  });

  it("is the selected worktree's project, else the only live project, else none", async () => {
    const { all, offline } = await world();
    expect(newWorktreeProject(all, "d1-p2-l3" as never)?.id).toBe("d1-p2");
    expect(newWorktreeProject(all, undefined)).toBeUndefined();
    const one = all.filter((c) => c.project.id === "d1-p1");
    expect(newWorktreeProject(one, undefined)?.id).toBe("d1-p1");
    expect(newWorktreeProject(one, "d1-p2-l3" as never)?.id).toBe("d1-p1");
    expect(newWorktreeProject(offline("d1").filter((c) => c.live), "d1-p1-l1" as never)).toBeUndefined();
  });
});
