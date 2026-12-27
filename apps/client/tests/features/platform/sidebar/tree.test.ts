// The sidebar tree (2174 FR-018, FR-020, FR-022, US6 scenarios 1, 3, 8; data-model *Sidebar tree row*).
import {
  daemonId,
  locationId,
  projectId,
  sessionId,
  type Location,
  type Snapshot,
} from "@micold/protocol";
import { buildFixture } from "@micold/protocol/mock";
import {
  ancestorKeys,
  buildTree,
  defaultExpanded,
  visibleRows,
  worktreesInOrder,
  type TreeRow,
} from "../../../../src/features/platform/sidebar/tree";
import { sidebarTree } from "../../../../src/features/platform/sidebar/store";

const D = daemonId("d");
const P = projectId("p");
const Q = projectId("q");

function loc(id: string, extra: Partial<Location> = {}, project = P): Location {
  return {
    id: locationId(id),
    projectId: project,
    name: id,
    branch: `b/${id}`,
    isDefault: id === "main" || id === "qmain",
    ...extra,
  };
}

function snap(locations: Location[], offline = false): Snapshot {
  return {
    seq: 0,
    daemons: [{ id: D, name: "box", status: offline ? "offline" : "online" }],
    projects: [
      { id: P, daemonId: D, name: "Alpha" },
      { id: Q, daemonId: D, name: "Beta" },
    ],
    locations,
    sessions: [
      {
        id: sessionId("s1"),
        locationId: locationId("child"),
        name: "Fix login",
        kind: "structured",
        state: "idle",
      },
    ],
  };
}

const kids = (r: TreeRow): TreeRow[] =>
  r.kind === "session" ? [] : r.children;

/** "key(children…)" for a compact shape assertion. */
function shape(rows: readonly TreeRow[]): string {
  return rows
    .map((r) =>
      r.kind === "session"
        ? r.key.split("/").at(-1)!
        : `${r.key.split("/").at(-1)}(${shape(r.children)})`,
    )
    .join(",");
}

describe("buildTree", () => {
  it("nests daemon › project › default › worktrees by parent, sessions before child worktrees", () => {
    const tree = buildTree(
      snap([
        loc("main"),
        loc("child", { parentId: locationId("mid") }),
        loc("mid"),
        loc("qmain", {}, Q),
      ]),
    );
    expect(shape(tree)).toBe("d(p(main(mid(child(s1)))),q(qmain()))");
  });

  it("puts a worktree whose parent is absent, unlisted, of another project or in a cycle under default", () => {
    const tree = buildTree(
      snap([
        loc("main"),
        loc("none"),
        loc("gone", { parentId: locationId("nowhere") }),
        loc("other", { parentId: locationId("qmain") }),
        loc("a", { parentId: locationId("b") }),
        loc("b", { parentId: locationId("a") }),
        loc("qmain", {}, Q),
      ]),
    );
    const p = kids(tree[0]!)[0]!;
    expect(kids(p).map((r) => r.key)).toEqual(["d/p/main"]);
    expect(shape(kids(p))).toBe("main(none(),gone(),other(),a(),b())");
  });

  it("reuses store.ts's row keys and marks rows under an offline daemon", () => {
    const tree = buildTree(
      snap([loc("main"), loc("child", { parentId: locationId("main") })], true),
    );
    const child = kids(kids(kids(tree[0]!)[0]!)[0]!)[0]!;
    expect(child.key).toBe("d/p/child");
    expect(child.kind === "worktree" && child.children[0]!.key).toBe(
      "d/p/child/s1",
    );
    expect(child.offline).toBe(true);
  });

  it("is memoised per snapshot", () => {
    const s = snap([loc("main")]);
    expect(buildTree(s)).toBe(buildTree(s));
  });
});

describe("visibleRows", () => {
  const s = snap([
    loc("main"),
    loc("child", { parentId: locationId("main") }),
    loc("qmain", {}, Q),
  ]);
  const tree = buildTree(s);

  it("opens daemons, projects and default rows by default, with aria positions", () => {
    const rows = visibleRows(tree, defaultExpanded(tree));
    expect(
      rows.map((r) => [r.row.key, r.level, r.posInSet, r.setSize, r.expanded]),
    ).toEqual([
      ["d", 1, 1, 1, true],
      ["d/p", 2, 1, 2, true],
      ["d/p/main", 3, 1, 1, true],
      ["d/p/child", 4, 1, 1, false],
      ["d/q", 2, 2, 2, true],
      ["d/q/qmain", 3, 1, 1, false],
    ]);
    expect(rows.find((r) => r.row.key === "d/q/qmain")!.expandable).toBe(false);
    expect(rows[3]!.parentKey).toBe("d/p/main");
  });

  it("filters case-insensitively by name, branch or session label, keeping ancestors open", () => {
    const expanded = new Set(["d"]);
    expect(visibleRows(tree, expanded, "LOGIN").map((r) => r.row.key)).toEqual([
      "d",
      "d/p",
      "d/p/main",
      "d/p/child",
      "d/p/child/s1",
    ]);
    expect(
      visibleRows(tree, expanded, "b/qmain").map((r) => r.row.key),
    ).toEqual(["d", "d/q", "d/q/qmain"]);
    expect(visibleRows(tree, expanded, "beta").map((r) => r.row.key)).toEqual([
      "d",
      "d/q",
    ]);
  });

  it("finds the default worktree by its label and by its own name (2198 FR-001)", () => {
    const expanded = new Set(["d"]);
    const keys = (q: string) => visibleRows(tree, expanded, q, undefined, "default worktree").map((r) => r.row.key);
    expect(keys("default wor")).toContain("d/p/main");
    expect(keys("main")).toContain("d/p/main");
    expect(keys("default wor")).not.toContain("d/p/child");
  });

  it("returns no rows when nothing matches, and the saved expansion once cleared", () => {
    const expanded = new Set(["d"]);
    expect(visibleRows(tree, expanded, "zzz")).toEqual([]);
    expect(visibleRows(tree, expanded, "").map((r) => r.row.key)).toEqual([
      "d",
      "d/p",
      "d/q",
    ]);
  });

  it("builds and filters 500 rows in under 16 ms", () => {
    const big = buildFixture();
    // 2 daemons, 6 projects, 30 worktrees, 60 sessions: copy it to over 500 rows.
    const many: Snapshot = {
      ...big,
      locations: [...big.locations],
      sessions: [...big.sessions],
    };
    for (let i = 0; i < 400; i += 1)
      many.sessions.push({ ...big.sessions[i % 60]!, id: sessionId(`x${i}`) });
    const t0 = performance.now();
    const t = buildTree(many);
    visibleRows(
      t,
      new Set(
        t.flatMap(function all(r: TreeRow): string[] {
          return r.kind === "session"
            ? []
            : [r.key, ...r.children.flatMap(all)];
        }),
      ),
      "feature",
    );
    expect(performance.now() - t0).toBeLessThan(16);
  });
});

describe("worktreesInOrder", () => {
  it("lists worktrees depth-first, as the tree shows them", () => {
    const s = snap([
      loc("main"),
      loc("b2"),
      loc("b3", { parentId: locationId("b2") }),
      loc("b4", { parentId: locationId("main") }),
    ]);
    expect(worktreesInOrder(s).map((w) => w.row.location.id)).toEqual([
      "main",
      "b2",
      "b3",
      "b4",
    ]);
    const fixture = buildFixture();
    expect(
      worktreesInOrder(fixture)
        .slice(0, 5)
        .map((w) => w.row.location.name),
    ).toEqual(["main", "feature-2", "feature-3", "feature-4", "feature-5"]);
  });
});

describe("ancestorKeys", () => {
  it("names every row above a session, so its worktree can be opened to show it (M4b auto-expand)", () => {
    const fixture = buildFixture();
    const tree = buildTree(fixture);
    // feature-3 nests under feature-2, which is closed by default.
    expect(ancestorKeys(tree, sessionId("d1-p1-l3-s1"))).toEqual(["d1", "d1/d1-p1", "d1/d1-p1/d1-p1-l1", "d1/d1-p1/d1-p1-l2", "d1/d1-p1/d1-p1-l3"]);
    expect(ancestorKeys(tree, sessionId("none"))).toBeUndefined();
  });
});


// #2778 D18, #2460 FR-018: a coordinator's state area stays in the snapshot, so the coordinator
// page finds its session, but neither the project tree nor the sidebar groups show it.
describe("a coordinator's state area", () => {
  it("is in neither the tree nor the sidebar groups", () => {
    const snap = buildFixture();
    const area = { ...snap.projects[0]!, id: projectId("area"), name: "Ops area", coordinator: "c1" };
    const l = { ...snap.locations[0]!, id: locationId("area-l"), projectId: area.id };
    const s = { ...snap.sessions[0]!, id: sessionId("area-s"), locationId: l.id };
    const withArea: Snapshot = { ...snap, projects: [...snap.projects, area], locations: [...snap.locations, l], sessions: [...snap.sessions, s] };
    expect(buildTree(withArea)).toEqual(buildTree(snap));
    const groups = sidebarTree(withArea).flatMap((d) => d.projects.map((p) => p.project.id));
    expect(groups).toEqual(sidebarTree(snap).flatMap((d) => d.projects.map((p) => p.project.id)));
  });
});
