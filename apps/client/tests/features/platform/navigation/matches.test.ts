// The sessions in sidebar order (#2061): the steps and the open session's path.
import { buildFixture } from "@micold/protocol/mock";
import { breadcrumb, neighbourSession, sessionEntries } from "../../../../src/features/platform/navigation/matches";

describe("session entries", () => {
  const entries = sessionEntries(buildFixture(), (s) => s.name || "untitled");

  it("lists every session as project / worktree / session", () => {
    expect(entries.length).toBe(buildFixture().sessions.length);
    expect(entries[0]!.label).toMatch(/^workstation \/ project-\d+ \/ main \/ /);
  });

  it("leaves the daemon out with a single daemon", () => {
    const one = buildFixture();
    one.daemons = one.daemons.slice(0, 1);
    expect(sessionEntries(one, (s) => s.name)[0]!.label).toMatch(/^project-\d+ \/ main \/ /);
  });

});

describe("sidebar order moves (#2061 T089) and breadcrumb (T090)", () => {
  const fixture = buildFixture();
  const ids = sessionEntries(fixture, (s) => s.name).map((e) => e.session.id);

  it("steps to the next and previous session, from the Overview to either end, and stops at the ends", () => {
    expect(neighbourSession(fixture, undefined, 1)).toBe(ids[0]);
    expect(neighbourSession(fixture, undefined, -1)).toBe(ids[ids.length - 1]);
    expect(neighbourSession(fixture, ids[0], 1)).toBe(ids[1]);
    expect(neighbourSession(fixture, ids[1], -1)).toBe(ids[0]);
    expect(neighbourSession(fixture, ids[0], -1)).toBeUndefined();
    expect(neighbourSession(fixture, ids[ids.length - 1], 1)).toBeUndefined();
  });

  it("shows the worktree by the given name, and filters by it (2198 FR-001)", () => {
    const named = (l: { isDefault: boolean; name: string }) => (l.isDefault ? "default worktree" : l.name);
    const withLabel = sessionEntries(fixture, (s) => s.name, named);
    expect(withLabel[0]!.label).toMatch(/^workstation \/ project-\d+ \/ default worktree \//);
    expect(withLabel.some((e) => e.label.includes("default worktree"))).toBe(true);
    expect(breadcrumb(fixture, ids[0]!, named)).toMatch(/^workstation \/ project-\d+ \/ default worktree$/);
  });

  it("names the session's place without the session", () => {
    expect(breadcrumb(fixture, ids[0]!)).toMatch(/^workstation \/ project-\d+ \/ main$/);
    expect(breadcrumb(fixture, "gone" as never)).toBeUndefined();
  });
});
