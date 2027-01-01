import { isAuthFailure } from "../src/api";
import { createMockApi, LONG_TRANSCRIPT_ENTRIES, MOCK_SENTINEL } from "../src/mock";
import type { Change, ConnectionState } from "../src/types";
import type { TranscriptEvent } from "../src/api";
import { daemonId as daemonIdOf, projectId as projectIdOf, sessionId } from "../src/types";

describe("mock orchestrator", () => {
  it("carries the bundle-check sentinel", () => {
    expect(MOCK_SENTINEL).toBe("__MICOLD_MOCK__");
  });

  it("marks the realm at runtime, so a minifier cannot drop the sentinel", () => {
    delete (globalThis as Record<string, unknown>)[MOCK_SENTINEL];
    createMockApi();
    expect((globalThis as Record<string, unknown>)[MOCK_SENTINEL]).toBe(true);
  });

  it("serves the fixture: 2 daemons, 6 projects, 30 worktrees, 64 sessions, linked", async () => {
    const { api } = createMockApi();
    const snap = await api.orchestrator.getSnapshot();
    expect([snap.daemons.length, snap.projects.length, snap.locations.length, snap.sessions.length]).toEqual([2, 6, 30, 64]);
    const daemons = new Set(snap.daemons.map((d) => d.id));
    const projects = new Set(snap.projects.map((p) => p.id));
    const locations = new Set(snap.locations.map((l) => l.id));
    expect(snap.projects.every((p) => daemons.has(p.daemonId))).toBe(true);
    expect(snap.locations.every((l) => projects.has(l.projectId))).toBe(true);
    expect(snap.sessions.every((s) => locations.has(s.locationId))).toBe(true);
    expect(snap.locations.filter((l) => l.isDefault)).toHaveLength(6);
    expect(new Set(snap.sessions.map((s) => s.state)).size).toBe(5);
  });

  it("reports the caller as owner by default (R4)", () => {
    const { api } = createMockApi();
    expect(api.orchestrator.caller.get()).toBe("owner");
  });

  it("lets a waiting worker go on at its last size, and refuses otherwise (#3079)", async () => {
    const { api, control } = createMockApi();
    const go = () => api.orchestrator.continueAtLastSize("u1");
    await expect(go()).rejects.toMatchObject({ reason: "not_waiting_for_room" });
    control.seedWaitingWorker("u1");
    control.setRole("viewer");
    await expect(go()).rejects.toMatchObject({ code: "forbidden" });
    control.setRole("owner");
    await expect(go()).resolves.toBeUndefined();
    await expect(go()).resolves.toBeUndefined();
  });

  it("says whether there is room for an open proposal of a size, to viewers too (#3079)", async () => {
    const { api, control } = createMockApi();
    const propose = (id: string, over: object = {}) =>
      control.pushChange({ kind: "upsert", entity: { type: "question", value: { request_id: id, proposal: { id, setting: "memory", state: "open", ...over } } as never } });
    propose("p1");
    propose("p2", { setting: "model" });
    propose("p3", { state: "declined" });
    const room = (id: string) => api.orchestrator.proposalRoom(id);
    control.setRole("viewer");
    await expect(room("p1")).resolves.toMatchObject({ answer: "unknown", at: expect.any(Number) });
    control.setProposalRoom("p1", "no_room");
    await expect(room("p1")).resolves.toMatchObject({ answer: "no_room" });
    control.setProposalRoom("p1", "not_a_larger_size");
    await expect(room("p1")).rejects.toMatchObject({ reason: "not_a_larger_size" });
    control.setProposalRoom("p1", "unavailable");
    await expect(room("p1")).rejects.toMatchObject({ code: "unavailable" });
    await expect(room("p2")).rejects.toMatchObject({ reason: "not_a_larger_size" });
    await expect(room("p3")).rejects.toMatchObject({ reason: "not_open" });
    await expect(room("none")).rejects.toMatchObject({ reason: "not_open" });
  });

  it("setRole changes the caller's role and notifies subscribers", () => {
    const { api, control } = createMockApi();
    const seen: string[] = [];
    api.orchestrator.caller.subscribe((role) => seen.push(role));
    control.setRole("viewer");
    expect(api.orchestrator.caller.get()).toBe("viewer");
    control.setRole("operator");
    expect(seen).toEqual(["viewer", "operator"]);
  });

  it("returns a copy, so a caller cannot change the mock's state", async () => {
    const { api } = createMockApi();
    const a = await api.orchestrator.getSnapshot();
    a.sessions.length = 0;
    expect((await api.orchestrator.getSnapshot()).sessions).toHaveLength(64);
  });

  it("delivers pushed changes in batches, applies them and replays after sinceSeq", async () => {
    const { api, control } = createMockApi();
    const base = (await api.orchestrator.getSnapshot()).seq;
    const batches: Change[][] = [];
    const off = api.orchestrator.subscribe(base, (b) => batches.push(b));
    const first = (await api.orchestrator.getSnapshot()).sessions[0]!;
    control.pushChange({ kind: "session-state", sessionId: first.id, state: "error" });
    control.pushBatch([
      { kind: "daemon-status", daemonId: first.id as never, status: "offline" },
      { kind: "remove", entity: { type: "session", id: sessionId("nope") } },
    ]);
    expect(batches.map((b) => b.map((c) => c.seq))).toEqual([[base + 1], [base + 2, base + 3]]);
    const snap = await api.orchestrator.getSnapshot();
    expect(snap.seq).toBe(base + 3);
    expect(snap.sessions[0]!.state).toBe("error");
    off();
    control.pushChange({ kind: "session-state", sessionId: first.id, state: "idle" });
    expect(batches).toHaveLength(2);
    const replay: Change[][] = [];
    api.orchestrator.subscribe(base + 2, (b) => replay.push(b));
    expect(replay.flat().map((c) => c.seq)).toEqual([base + 3, base + 4]);
  });

  it("applies daemon status, upsert after a key and remove", async () => {
    const { api, control } = createMockApi();
    const snap = await api.orchestrator.getSnapshot();
    const d = snap.daemons[1]!;
    const loc = snap.locations[0]!;
    control.pushChange({ kind: "daemon-status", daemonId: d.id, status: "needs-update" });
    const added = { ...snap.sessions[0]!, id: sessionId("new"), name: "new" };
    control.pushChange({ kind: "upsert", entity: { type: "session", value: added }, afterKey: snap.sessions[0]!.id });
    control.pushChange({ kind: "upsert", entity: { type: "location", value: { ...loc, name: "renamed" } } });
    control.pushChange({ kind: "upsert", entity: { type: "project", value: { ...snap.projects[0]!, id: "p-new" as never } } });
    control.pushChange({ kind: "remove", entity: { type: "daemon", id: snap.daemons[0]!.id } });
    const next = await api.orchestrator.getSnapshot();
    expect(next.daemons.map((x) => x.status)).toEqual(["needs-update"]);
    expect(next.sessions[1]!.id).toBe("new");
    expect(next.locations[0]!.name).toBe("renamed");
    expect(next.projects.at(-1)!.id).toBe("p-new");
  });

  it("drops and restores the connection, notifying subscribers", () => {
    const { api, control } = createMockApi();
    const seen: ConnectionState[] = [];
    api.orchestrator.connection.subscribe((s) => seen.push(s));
    expect(api.orchestrator.connection.get()).toEqual({ kind: "connected" });
    control.dropConnection();
    control.dropConnection();
    control.goOffline();
    control.restoreConnection();
    expect(seen).toEqual([
      { kind: "reconnecting", attempt: 1 },
      { kind: "reconnecting", attempt: 2 },
      { kind: "offline" },
      { kind: "connected" },
    ]);
  });
});

describe("mock auth", () => {
  it("reports two configured providers and one that is not", async () => {
    const { api } = createMockApi();
    const providers = await api.auth.listProviders();
    expect(providers.filter((p) => p.configured).map((p) => p.name)).toEqual(["GitHub", "Google"]);
    expect(providers.filter((p) => !p.configured)).toHaveLength(1);
  });

  it("can be configured with other providers", async () => {
    const { api, control } = createMockApi();
    control.setProviders([]);
    expect(await api.auth.listProviders()).toEqual([]);
  });

  it("signs in to a memory session and signs out", async () => {
    const { api } = createMockApi();
    const result = await api.auth.signIn("github");
    expect(isAuthFailure(result)).toBe(false);
    expect(api.auth.currentSession()).toBe(result);
    await api.auth.signOut();
    expect(api.auth.currentSession()).toBeNull();
  });

  it("refuses, cancels and refuses an unconfigured provider, with no session", async () => {
    const { api, control } = createMockApi();
    control.setSignInOutcome("refused");
    expect(await api.auth.signIn("github")).toEqual({ failure: "refused" });
    control.setSignInOutcome("cancelled");
    expect(await api.auth.signIn("github")).toEqual({ failure: "cancelled" });
    control.setSignInOutcome("signedIn");
    expect(await api.auth.signIn("gitlab")).toEqual({ failure: "refused" });
    expect(api.auth.currentSession()).toBeNull();
  });

  it.each(["uninvited", "rateLimited", "expired", "removed", "invalidInvite", "failed"] as const)(
    "reports the %s outcome as a failure with no session (FR-023)",
    async (outcome) => {
      const { api, control } = createMockApi();
      control.setSignInOutcome(outcome);
      expect(await api.auth.signIn("github")).toEqual({ failure: outcome });
      expect(api.auth.currentSession()).toBeNull();
    },
  );

  it("takes the invite and the route a sign-in was started with, as the real one does", async () => {
    const { api } = createMockApi();
    expect(isAuthFailure(await api.auth.signIn("github", { invite: "inv-1", returnTo: "/sessions/s1" }))).toBe(false);
  });

  it("expires a session mid-use and tells the listeners", async () => {
    const { api, control } = createMockApi();
    await api.auth.signIn("google");
    const lost = jest.fn();
    const off = api.auth.onSessionLost(lost);
    control.expireSession();
    expect(lost).toHaveBeenCalledTimes(1);
    expect(api.auth.currentSession()).toBeNull();
    off();
    control.expireSession();
    expect(lost).toHaveBeenCalledTimes(1);
  });

  it("gives two mock instances separate sessions and distinct tokens", async () => {
    const a = createMockApi().api;
    const b = createMockApi().api;
    const sa = await a.auth.signIn("github");
    expect(b.auth.currentSession()).toBeNull();
    const sb = await b.auth.signIn("github");
    expect((sa as { accessToken: string }).accessToken).not.toBe((sb as { accessToken: string }).accessToken);
  });
});

describe("mock echo agent", () => {
  it("runs a subagent for a prompt that mentions one (#2061 T268): its entries name the run, a result names its call", async () => {
    const { api } = createMockApi();
    const ref = { daemon: daemonIdOf("d1"), project: projectIdOf("d1-p1"), session: sessionId("d1-p1-l1-s1") };
    await api.orchestrator.sendPrompt(ref, "start a subagent");
    const opened = await new Promise<TranscriptEvent>((resolve) => api.orchestrator.openTranscript(ref).onEvent(resolve));
    const entries = opened.type === "opened" ? opened.entries : [];
    const call = entries.find((e) => e.kind === "tool_call" && e.text.startsWith("Task "));
    expect(call?.parent_tool_use_id).toBeUndefined();
    const run = entries.filter((e) => e.parent_tool_use_id === call?.tool_use_id);
    expect(run.map((e) => e.kind)).toEqual(["text", "tool_call", "tool_result"]);
    expect(entries.some((e) => e.kind === "tool_result" && e.tool_use_id === call?.tool_use_id && !e.parent_tool_use_id)).toBe(true);
  });

  const ref = { daemon: daemonIdOf("d1"), project: projectIdOf("d1-p1"), session: sessionId("d1-p1-l1-s1") };

  /** The user's texts as a transcript opened now shows them. */
  const userTexts = async (api: ReturnType<typeof createMockApi>["api"]) => {
    const opened = await new Promise<TranscriptEvent>((resolve) => api.orchestrator.openTranscript(ref).onEvent(resolve));
    return opened.type === "opened" ? opened.entries.filter((e) => e.role === "user" && e.kind === "text").map((e) => e.text) : [];
  };

  it("adds prompts as another window sends them: to an open transcript, and to one opened later (2376)", async () => {
    const { api, control } = createMockApi();
    const before = await userTexts(api);
    const events: TranscriptEvent[] = [];
    api.orchestrator.openTranscript(ref).onEvent((e) => events.push(e));
    await Promise.resolve();
    control.addPrompts(ref.session, ["one", "two"]);
    await Promise.resolve();
    expect(events.flatMap((e) => (e.type === "entries" ? e.entries : [])).map((e) => [e.role, e.kind, e.text])).toEqual([
      ["user", "text", "one"],
      ["user", "text", "two"],
    ]);
    expect(await userTexts(api)).toEqual([...before, "one", "two"]);
  });

  it("empties a transcript, as that of a session nothing was sent to (2376)", async () => {
    const { api, control } = createMockApi();
    expect(await userTexts(api)).not.toEqual([]);
    control.clearTranscript(ref.session);
    expect(await userTexts(api)).toEqual([]);
  });

  it("refuses the next prompt only, and shows nothing of it (2376)", async () => {
    const { api, control } = createMockApi();
    const before = await userTexts(api);
    control.refuseNextPrompt();
    await expect(api.orchestrator.sendPrompt(ref, "no")).rejects.toMatchObject({ code: "refused" });
    await api.orchestrator.sendPrompt(ref, "yes");
    expect(await userTexts(api)).toEqual([...before, "yes"]);
  });

  it("shows a prompt's text alone, without its pictures, as the daemon does (2376)", async () => {
    const { api } = createMockApi();
    await api.orchestrator.sendPrompt(ref, "look", [{ name: "a.png", data: "iVBORw==" }]);
    expect((await userTexts(api)).at(-1)).toBe("look");
  });

  it("seeds a long finished history on request (#2249)", async () => {
    const { api, control } = createMockApi();
    control.seedLongTranscript(ref.session);
    const opened = await new Promise<TranscriptEvent>((resolve) => api.orchestrator.openTranscript(ref).onEvent(resolve));
    const entries = opened.type === "opened" ? opened.entries : [];
    expect(entries.length).toBeGreaterThan(LONG_TRANSCRIPT_ENTRIES);
    expect(entries.at(-2)?.text).toBe("Echo: long history");
    expect(entries.at(-1)).toMatchObject({ kind: "status", turn_end: true, usage: { input_tokens: 1200 } });
    expect(new Set(entries.map((e) => e.seq)).size).toBe(entries.length);
  });

  it("seeds a 30-entry run of ten tool calls, each answered (2296 SC-001)", async () => {
    const { api, control } = createMockApi();
    control.seedToolRun(ref.session);
    const opened = await new Promise<TranscriptEvent>((resolve) => api.orchestrator.openTranscript(ref).onEvent(resolve));
    const entries = opened.type === "opened" ? opened.entries : [];
    const seeded = entries.filter((e) => e.tool_use_id?.startsWith("toolu_mock_run_") || e.text === "Run the ten checks" || /^Check \d$/.test(e.text));
    expect(seeded).toHaveLength(30);
    expect(seeded.filter((e) => e.kind === "tool_call")).toHaveLength(10);
    expect(seeded.filter((e) => e.kind === "tool_result")).toHaveLength(10);
  });

  it("seeds the tool-card edge cases (2296 FR-003)", async () => {
    const { api, control } = createMockApi();
    control.seedToolEdgeCases(ref.session);
    const opened = await new Promise<TranscriptEvent>((resolve) => api.orchestrator.openTranscript(ref).onEvent(resolve));
    const entries = opened.type === "opened" ? opened.entries : [];
    expect(entries.some((e) => e.kind === "tool_result" && e.is_error)).toBe(true);
    expect(entries.some((e) => e.kind === "tool_result" && e.truncated)).toBe(true);
    expect(entries.some((e) => e.kind === "tool_result" && e.tool_use_id === "toolu_mock_edge_orphan")).toBe(true);
    expect(entries.some((e) => e.tool_use_id === "toolu_mock_edge_running" && e.kind === "tool_result")).toBe(false);
  });

  it("ends a CLI crash prompt with a cli_exited turn and no result for the subagent (#2198 M4)", async () => {
    const { api } = createMockApi();
    await api.orchestrator.sendPrompt(ref, "CLI crash please");
    const opened = await new Promise<TranscriptEvent>((resolve) => api.orchestrator.openTranscript(ref).onEvent(resolve));
    const entries = opened.type === "opened" ? opened.entries : [];
    const call = entries.find((e) => e.kind === "tool_call" && e.text.startsWith("Task "));
    expect(call).toBeDefined();
    expect(entries.some((e) => e.kind === "tool_result" && e.tool_use_id === call?.tool_use_id)).toBe(false);
    const last = entries.at(-1);
    expect([last?.turn_end, last?.cli_exited]).toEqual([true, true]);
    expect(entries.some((e) => e.parent_tool_use_id === call?.tool_use_id && e.kind === "text")).toBe(true);
  });

  describe("background subagent (#2198 M4)", () => {
    beforeEach(() => jest.useFakeTimers());
    afterEach(() => jest.useRealTimers());

    it("answers the launch at once, ends the turn, then reports the run finished with a second result", async () => {
      const { api } = createMockApi();
      const events: TranscriptEvent[] = [];
      api.orchestrator.openTranscript(ref).onEvent((e) => events.push(e));
      await api.orchestrator.sendPrompt(ref, "run a background subagent");
      await jest.advanceTimersByTimeAsync(0);
      const early = events.flatMap((e) => (e.type === "entries" ? e.entries : e.type === "opened" ? e.entries : []));
      const call = early.find((e) => e.kind === "tool_call" && e.text.includes("run_in_background"));
      expect(call).toBeDefined();
      const results = () => events.flatMap((e) => (e.type === "entries" ? e.entries : [])).filter((e) => e.kind === "tool_result" && e.tool_use_id === call?.tool_use_id);
      expect(results().map((e) => e.text)).toEqual(["Async agent launched successfully."]);
      expect(early.some((e) => e.turn_end)).toBe(true);
      await jest.advanceTimersByTimeAsync(1500);
      expect(results().map((e) => e.text)).toEqual(["Async agent launched successfully.", "The build passed."]);
    });

    it("reports nothing once the session has ended", async () => {
      const { api } = createMockApi();
      const events: TranscriptEvent[] = [];
      api.orchestrator.openTranscript(ref).onEvent((e) => events.push(e));
      await api.orchestrator.sendPrompt(ref, "run a background subagent");
      await jest.advanceTimersByTimeAsync(0);
      await api.orchestrator.endSession(ref);
      const before = events.length;
      await jest.advanceTimersByTimeAsync(1500);
      expect(events.length).toBe(before);
    });
  });

  describe("#2232 US1 triggers", () => {
    beforeEach(() => jest.useFakeTimers());
    afterEach(() => jest.useRealTimers());
    const collect = (events: TranscriptEvent[]) => events.flatMap((e) => (e.type === "entries" || e.type === "opened" ? e.entries : []));

    it("answers a refused background call with an error result", async () => {
      const { api } = createMockApi();
      const events: TranscriptEvent[] = [];
      api.orchestrator.openTranscript(ref).onEvent((e) => events.push(e));
      await api.orchestrator.sendPrompt(ref, "refused background please");
      await jest.advanceTimersByTimeAsync(0);
      const all = collect(events);
      const call = all.find((e) => e.kind === "tool_call" && e.text.includes("run_in_background"));
      expect(call).toBeDefined();
      const result = all.find((e) => e.kind === "tool_result" && e.tool_use_id === call?.tool_use_id);
      expect(result?.is_error).toBe(true);
    });

    it("exits the CLI while idle one second after launching a background run, unless the session ended", async () => {
      const { api } = createMockApi();
      const events: TranscriptEvent[] = [];
      api.orchestrator.openTranscript(ref).onEvent((e) => events.push(e));
      await api.orchestrator.sendPrompt(ref, "idle exit please");
      await jest.advanceTimersByTimeAsync(0);
      expect(collect(events).some((e) => e.cli_exited)).toBe(false);
      await jest.advanceTimersByTimeAsync(1000);
      expect(collect(events).filter((e) => e.cli_exited && e.turn_end)).toHaveLength(1);
    });

    it("sends no idle exit once the session has ended", async () => {
      const { api } = createMockApi();
      const events: TranscriptEvent[] = [];
      api.orchestrator.openTranscript(ref).onEvent((e) => events.push(e));
      await api.orchestrator.sendPrompt(ref, "idle exit please");
      await jest.advanceTimersByTimeAsync(0);
      await api.orchestrator.endSession(ref);
      await jest.advanceTimersByTimeAsync(1000);
      expect(collect(events).some((e) => e.cli_exited)).toBe(false);
    });
  });
});

describe("the mock's session command list (#2351)", () => {
  const ref = { daemon: daemonIdOf("d1"), project: projectIdOf("p1"), session: sessionId("d1-p1-l1-s1") };
  const settle = async () => {
    for (let i = 0; i < 5; i++) await Promise.resolve();
  };

  it("carries a reported list on open, pushes the next one with a higher seq, and to that session only", async () => {
    const { api, control } = createMockApi();
    const seen: TranscriptEvent[] = [];
    const other: TranscriptEvent[] = [];
    control.reportCommands(ref.session, [{ name: "a-skill", kind: "skill" }]);
    api.orchestrator.openTranscript(ref).onEvent((e) => seen.push(e));
    api.orchestrator.openTranscript({ ...ref, session: sessionId("d1-p1-l1-s2") }).onEvent((e) => other.push(e));
    await settle();
    control.reportCommands(ref.session, [{ name: "new-skill", kind: "skill" }]);
    expect(seen).toEqual([
      expect.objectContaining({ type: "opened", commands: [{ name: "a-skill", kind: "skill" }], commandsSeq: 1 }),
      { type: "commands", seq: 2, commands: [{ name: "new-skill", kind: "skill" }] },
    ]);
    expect(other).toEqual([expect.not.objectContaining({ commands: expect.anything() })]);
  });
});
