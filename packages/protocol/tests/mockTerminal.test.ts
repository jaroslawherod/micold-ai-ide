// #2061 T020: the mock's session control and its echo terminal.
import type { TerminalEvent } from "../src/api";
import { createMockApi } from "../src/mock";
import type { Change } from "../src/types";

const text = (s: string) => new TextEncoder().encode(s);
const decode = (events: TerminalEvent[]) =>
  events.flatMap((e) => (e.type === "output" ? [new TextDecoder().decode(e.data)] : [])).join("");

async function mockWithLocation() {
  const { api, control } = createMockApi();
  const snap = await api.orchestrator.getSnapshot();
  const location = snap.locations[0]!;
  const project = snap.projects.find((p) => p.id === location.projectId)!;
  return { api, control, snap, where: { daemon: project.daemonId, project: project.id, location: location.id } };
}

describe("mock session control (#2061)", () => {
  it("offers two providers on a daemon", async () => {
    const { api, where } = await mockWithLocation();
    await expect(api.orchestrator.listProviders(where.daemon)).resolves.toEqual(["claude_code", "codex"]);
  });

  it("creates a terminal session that the feed upserts, and ends it with a remove", async () => {
    const { api, snap, where } = await mockWithLocation();
    const batches: Change[] = [];
    api.orchestrator.subscribe(snap.seq, (b) => batches.push(...b));
    const id = await api.orchestrator.createSession(where, "terminal");
    expect(batches.at(-1)).toMatchObject({ kind: "upsert", entity: { type: "session", value: { id, kind: "terminal", locationId: where.location } } });
    await api.orchestrator.endSession({ daemon: where.daemon, session: id });
    expect(batches.at(-1)).toMatchObject({ kind: "remove", entity: { type: "session", id } });
    expect((await api.orchestrator.getSnapshot()).sessions.some((s) => s.id === id)).toBe(false);
  });
});

describe("mock terminal (#2061)", () => {
  it("echoes input as output and replays it to a later opener", async () => {
    const { api, where } = await mockWithLocation();
    const session = await api.orchestrator.createSession(where, "terminal");
    const first: TerminalEvent[] = [];
    const handle = api.orchestrator.openTerminal({ daemon: where.daemon, session });
    handle.onOutput((e) => first.push(e));
    await Promise.resolve();
    handle.write(text("echo hello\r"), 1);
    expect(first[0]).toMatchObject({ type: "opened", epoch: 1, start: 0, pos: 0 });
    expect(decode(first)).toContain("echo hello");
    const again: TerminalEvent[] = [];
    api.orchestrator.openTerminal({ daemon: where.daemon, session }).onOutput((e) => again.push(e));
    await Promise.resolve();
    expect(decode(again)).toBe(decode(first));
  });

  it("ends the terminal when the session ends", async () => {
    const { api, where } = await mockWithLocation();
    const session = await api.orchestrator.createSession(where, "terminal");
    const events: TerminalEvent[] = [];
    api.orchestrator.openTerminal({ daemon: where.daemon, session }).onOutput((e) => events.push(e));
    await Promise.resolve();
    await api.orchestrator.endSession({ daemon: where.daemon, session });
    expect(events.at(-1)).toEqual({ type: "ended", exitStatus: 0 });
  });

  it("holds a terminal in opening until released, then opens it (#2232)", async () => {
    const { api, control, where } = await mockWithLocation();
    const session = await api.orchestrator.createSession(where, "terminal");
    control.holdTerminalOpen();
    const events: TerminalEvent[] = [];
    api.orchestrator.openTerminal({ daemon: where.daemon, session }).onOutput((e) => events.push(e));
    await Promise.resolve();
    expect(events).toEqual([]);
    control.releaseTerminalOpen("open");
    expect(events[0]).toMatchObject({ type: "opened" });
    // The hold ends with the release: the next open is not held.
    api.orchestrator.openTerminal({ daemon: where.daemon, session }).onOutput((e) => events.push(e));
    await Promise.resolve();
    expect(events).toHaveLength(2);
  });

  it("refuses a held terminal on release, and not one that was closed meanwhile (#2232)", async () => {
    const { api, control, where } = await mockWithLocation();
    const session = await api.orchestrator.createSession(where, "terminal");
    control.holdTerminalOpen();
    const events: TerminalEvent[] = [];
    const kept = api.orchestrator.openTerminal({ daemon: where.daemon, session });
    kept.onOutput((e) => events.push(e));
    const closed = api.orchestrator.openTerminal({ daemon: where.daemon, session });
    closed.onOutput((e) => events.push({ type: "ended", exitStatus: 99 }));
    closed.close();
    control.releaseTerminalOpen("refused");
    expect(events).toEqual([{ type: "refused", reason: "not_found" }]);
  });
});
