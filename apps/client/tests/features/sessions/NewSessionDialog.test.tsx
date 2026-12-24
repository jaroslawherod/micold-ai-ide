// #2061 T024: the new-session dialog: kinds from the daemon plus Terminal, disabled with a reason when
// no daemon is online, a daemon refusal shown translated with the form left open; en and pl.
// 2310 T011: in two steps, Picker then Details; a `locationId` opens on Details.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, daemonId, locationId, sessionId, type LocationId, type Project, type SessionId } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { NewSessionDialog, type FirstPromptSource } from "../../../src/features/sessions/NewSessionDialog";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../src/i18n/localeStore";
import { buildTheme } from "../../../src/theme/buildTheme";
import { renderWithApi } from "../../support/renderWithApi";

type Where = { locationId?: LocationId; preferredLocationId?: LocationId; openSession?: SessionId; firstPrompt?: FirstPromptSource; onNewWorktree?: (project: Project) => void };
/** Renders the dialog on its first step; `open` goes on to the Details step. */
async function show(mock = createMockApi(), where: Where = {}) {
  const created: SessionId[] = [];
  const dismissed = jest.fn();
  const { view } = renderWithApi(
    <SnapshotProvider>
      <NewSessionDialog visible locationId={where.locationId} preferredLocationId={where.preferredLocationId} openSession={where.openSession} firstPrompt={where.firstPrompt} onNewWorktree={where.onNewWorktree} onDismiss={dismissed} onCreated={(id) => created.push(id)} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return { mock, created, dismissed };
}
const row = (id: string) => screen.getByTestId(`new-session-row-${id}`);
const rowChecked = (id: string) => row(id).props.accessibilityState?.checked;
const next = () => act(async () => fireEvent.press(screen.getByTestId("new-session-next")));
/** The dialog on Details: opened there with a `locationId`, else through the Picker's Next. */
async function open(mock = createMockApi(), where: Where = {}) {
  const shown = await show(mock, where);
  if (where.locationId === undefined && screen.queryByTestId("new-session-next")) await next();
  return shown;
}
const choose = async (mode: string) => {
  await act(async () => fireEvent.press(screen.getByTestId("new-session-mode-select")));
  await act(async () => fireEvent.press(screen.getByTestId(`new-session-mode-select-${mode}`)));
};
const start = () => act(async () => fireEvent.press(screen.getByRole("button", { name: "Start" })));
const modeShown = () => screen.getByTestId("new-session-mode-select").props.accessibilityLabel as string;

describe("NewSessionDialog", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("offers Terminal and the daemon's providers, and starts the chosen kind", async () => {
    const { mock, created } = await open();
    const calls: unknown[] = [];
    const real = mock.api.orchestrator.createSession;
    mock.api.orchestrator.createSession = (where, kind) => {
      calls.push(kind);
      return real(where, kind);
    };
    expect(screen.getByRole("radio", { name: "Terminal" })).toBeTruthy();
    expect(screen.getByRole("radio", { name: "claude_code" })).toBeTruthy();
    await fireEvent.press(screen.getByRole("radio", { name: "codex" }));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Start" })));
    expect(calls).toEqual([{ provider: "codex" }]);
    expect(created).toHaveLength(1);
  });

  it("has no Structured checkbox and sends no `structured`: the daemon starts Claude structured (#2225 FR-006)", async () => {
    const { mock, created } = await open();
    const calls: unknown[] = [];
    mock.api.orchestrator.createSession = async (_where, kind, options) => {
      calls.push([kind, options]);
      return "s-new" as SessionId;
    };
    for (const kind of ["Terminal", "codex", "claude_code"]) {
      await act(async () => fireEvent.press(screen.getByRole("radio", { name: kind })));
      expect(screen.queryByRole("checkbox")).toBeNull();
    }
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Start" })));
    expect(calls).toEqual([[{ provider: "claude_code" }, { permissionMode: "auto" }]]);
    expect(created).toEqual(["s-new"]);
  });

  // #2206 T019 (FR-010, FR-012, FR-017): the permission mode of a structured session.
  async function openStructured(options: unknown[][] = []) {
    const { mock, created } = await open();
    mock.api.orchestrator.createSession = async (_where, kind, opts) => {
      options.push([kind, opts]);
      return "s-new" as SessionId;
    };
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "claude_code" })));
    return { created };
  }

  it("pre-selects Auto among the five modes and sends it without a touch", async () => {
    const sent: unknown[][] = [];
    await openStructured(sent);
    expect(modeShown()).toBe("Permission mode: Auto");
    expect(screen.getByText(/classifier approves routine requests/)).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByTestId("new-session-mode-select")));
    expect(["auto", "default", "accept_edits", "plan", "bypass"].map((m) => screen.getByTestId(`new-session-mode-select-${m}`))).toHaveLength(5);
    await act(async () => fireEvent.press(screen.getByTestId("new-session-mode-select-auto")));
    await start();
    expect(sent).toEqual([[{ provider: "claude_code" }, { permissionMode: "auto" }]]);
  });

  it("sends the mode the user chose", async () => {
    const sent: unknown[][] = [];
    await openStructured(sent);
    await choose("plan");
    expect(modeShown()).toBe("Permission mode: Plan");
    await start();
    expect(sent).toEqual([[{ provider: "claude_code" }, { permissionMode: "plan" }]]);
  });

  it("asks before Bypass and keeps Auto when the user cancels", async () => {
    const sent: unknown[][] = [];
    await openStructured(sent);
    await choose("bypass");
    expect(screen.getByText(/without asking you first/)).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByTestId("bypass-cancel")));
    expect(modeShown()).toBe("Permission mode: Auto");
    await start();
    expect(sent[0]![1]).toEqual({ permissionMode: "auto" });
  });

  it("sends Bypass only after the confirmation", async () => {
    const sent: unknown[][] = [];
    await openStructured(sent);
    await choose("bypass");
    await act(async () => fireEvent.press(screen.getByTestId("bypass-confirm-use")));
    expect(modeShown()).toBe("Permission mode: Bypass");
    await start();
    expect(sent[0]![1]).toEqual({ permissionMode: "bypass" });
  });

  it("does not ask again when Bypass is picked while it is the mode (review A F4)", async () => {
    await openStructured([]);
    await choose("bypass");
    await act(async () => fireEvent.press(screen.getByTestId("bypass-confirm-use")));
    await choose("bypass");
    expect(screen.queryByText(/without asking you first/)).toBeNull();
    expect(modeShown()).toBe("Permission mode: Bypass");
  });

  it("shows no mode control for Terminal or another provider", async () => {
    await open();
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "Terminal" })));
    expect(screen.queryByTestId("new-session-mode")).toBeNull();
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "claude_code" })));
    expect(screen.getByTestId("new-session-mode")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "codex" })));
    expect(screen.queryByTestId("new-session-mode")).toBeNull();
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "Terminal" })));
    expect(screen.queryByTestId("new-session-mode")).toBeNull();
  });

  it("names the modes in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open();
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "claude_code" })));
    await act(async () => fireEvent.press(screen.getByTestId("new-session-mode-select")));
    for (const n of ["Domyślny", "Akceptuj edycje", "Plan", "Bypass"]) expect(screen.getAllByText(n).length).toBeGreaterThan(0); // "Domyślny" is also the model field's Default
  });

  it("never defaults to Bypass in the client's sources", () => {
    const fs = require("fs") as typeof import("fs");
    const src = fs.readFileSync(require.resolve("../../../src/features/sessions/permissionModes.ts"), "utf8");
    expect(src).toMatch(/DEFAULT_PERMISSION_MODE: PermissionMode = "auto"/);
  });

  it("has no Structured checkbox in Polish either (#2225 FR-006)", async () => {
    localeStore.getState().setLocale("pl");
    await open();
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "claude_code" })));
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  it("is disabled with a reason when no daemon is online", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    mock.control.pushBatch(snap.daemons.map((d) => ({ kind: "daemon-status", daemonId: d.id, status: "offline" }) as const));
    await show(mock);
    expect(screen.getByText("No daemon is online. Start one to create a session.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Next" })).toBeDisabled();
    expect(screen.queryByTestId("new-session-location-search")).toBeNull();
  });

  it("shows a refusal translated and stays open", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.createSession = () => Promise.reject(new ApiError("refused", "not_authorized"));
    const { created, dismissed } = await open(mock);
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Start" })));
    expect(screen.getByRole("alert")).toHaveTextContent("You may not use this daemon.");
    expect(created).toEqual([]);
    expect(dismissed).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Start" })).toBeTruthy();
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open();
    expect(screen.getByText("Nowa sesja")).toBeTruthy();
    expect(screen.getByRole("radio", { name: "Terminal" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Uruchom" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Anuluj" })).toBeTruthy();
  });
});

// 2174 T016 (US3 scenarios 2-5; FR-010, FR-011, FR-012, FR-040): the likely choices preselected, a
// location search, and Start as the one filled button.
describe("NewSessionDialog defaults and search", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  const checked = (name: string) => screen.getByRole("radio", { name }).props.accessibilityState?.checked;
  const locations = () => screen.getAllByRole("radio").map((r) => String(r.props.testID).replace("new-session-row-", ""));

  it("preselects the selected worktree", async () => {
    await show(createMockApi(), { preferredLocationId: locationId("d1-p2-l3") });
    expect(rowChecked("d1-p2-l3")).toBe(true);
  });

  it("falls back to the first online location when the selected worktree's daemon is offline (review A F1)", async () => {
    const mock = createMockApi();
    mock.control.pushChange({ kind: "daemon-status", daemonId: daemonId("d1"), status: "offline" });
    await show(mock, { preferredLocationId: locationId("d1-p2-l3") });
    expect(screen.queryByText(/not reachable now/)).toBeNull();
    expect(screen.queryByTestId("new-session-row-d1-p2-l3")).toBeNull();
    expect(rowChecked("d2-p1-l1")).toBe(true);
    await next();
    expect(screen.getByRole("button", { name: "Start" }).props.accessibilityState?.disabled).toBeFalsy();
  });

  it("preselects the worktree of the open session when none is selected", async () => {
    await show(createMockApi(), { openSession: sessionId("d2-p1-l4-s1") });
    expect(rowChecked("d2-p1-l4")).toBe(true);
  });

  it("prefers the selected worktree to the open session's", async () => {
    await show(createMockApi(), { preferredLocationId: locationId("d1-p2-l3"), openSession: sessionId("d2-p1-l4-s1") });
    expect(rowChecked("d1-p2-l3")).toBe(true);
  });

  it("preselects the first online location with neither", async () => {
    await show();
    expect(rowChecked("d1-p1-l1")).toBe(true);
  });

  it("preselects the daemon's default kind, and starts it with Start alone", async () => {
    const { mock, created } = await open(createMockApi(), { preferredLocationId: locationId("d1-p2-l3") });
    const calls: unknown[] = [];
    mock.api.orchestrator.createSession = async (where, kind) => {
      calls.push([where.location, kind]);
      return "s-new" as SessionId;
    };
    expect(checked("claude_code")).toBe(true);
    expect(checked("Terminal")).toBe(false);
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Start" })));
    expect(calls).toEqual([["d1-p2-l3", { provider: "claude_code" }]]);
    expect(created).toEqual(["s-new"]);
  });

  it("preselects Terminal when the daemon reports no default kind", async () => {
    const mock = createMockApi();
    const real = mock.api.orchestrator.getSettings;
    mock.api.orchestrator.getSettings = async (d) => ({ ...(await real(d)), defaultProvider: "" });
    await open(mock);
    expect(checked("Terminal")).toBe(true);
  });

  it("keeps a kind the user picked when the default arrives late", async () => {
    const mock = createMockApi();
    let answer: (v: Awaited<ReturnType<typeof mock.api.orchestrator.getSettings>>) => void = () => undefined;
    const real = mock.api.orchestrator.getSettings;
    const settings = await real(daemonId("d1"));
    mock.api.orchestrator.getSettings = () => new Promise((resolve) => (answer = resolve));
    await open(mock);
    expect(screen.getByRole("button", { name: "Start" }).props.accessibilityState?.disabled).toBe(true);
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "codex" })));
    await act(async () => answer(settings));
    expect(checked("codex")).toBe(true);
    expect(screen.getByRole("button", { name: "Start" }).props.accessibilityState?.disabled).toBeFalsy();
  });

  it("filters the locations by project, worktree or branch name, ignoring case", async () => {
    await show(createMockApi(), { preferredLocationId: locationId("d1-p2-l3") });
    expect(locations()).toHaveLength(30);
    const search = screen.getByLabelText("Search locations");
    await act(async () => fireEvent.changeText(search, "PROJECT-12"));
    // The checked location is Recent, first; the others follow in their project.
    expect(locations()).toEqual(["d1-p2-l3", "d1-p2-l1", "d1-p2-l2", "d1-p2-l4", "d1-p2-l5"]);
    await act(async () => fireEvent.changeText(search, "DEFAULT worktree"));
    expect(locations()).toContain("d1-p2-l1");
    await act(async () => fireEvent.changeText(search, "Feature-3"));
    expect(locations()).toHaveLength(6);
    await act(async () => fireEvent.changeText(search, "feature/4"));
    // The checked location stays listed, first, when the search hides it.
    expect(locations()).toHaveLength(7);
    expect(locations()[0]).toBe("d1-p2-l3");
    await act(async () => fireEvent.changeText(search, "nothing like it"));
    expect(locations()).toEqual(["d1-p2-l3"]);
    expect(screen.getByText("No location matches.")).toBeTruthy();
  });

  it("starts where the checked row shows, never at a location the search hid (review A F2)", async () => {
    const { mock } = await show(createMockApi(), { preferredLocationId: locationId("d1-p2-l3") });
    const calls: unknown[] = [];
    mock.api.orchestrator.createSession = async (where) => {
      calls.push(where.location);
      return "s-new" as SessionId;
    };
    await act(async () => fireEvent.changeText(screen.getByLabelText("Search locations"), "project-21"));
    expect(rowChecked("d1-p2-l3")).toBe(true);
    await next();
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Start" })));
    expect(calls).toEqual(["d1-p2-l3"]);
  });

  it("makes Start the one filled button", async () => {
    await open();
    const filled = buildTheme("light").colors.primary;
    const fill = (id: string) => StyleSheet.flatten(screen.getByTestId(`${id}-container`).props.style).backgroundColor;
    expect(fill("new-session-start")).toBe(filled);
    expect(fill("new-session-cancel")).not.toBe(filled);
  });
});

// 2310 T011 (FR-003, FR-004, FR-011 to FR-016): the two steps.
describe("NewSessionDialog steps", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  const L3 = locationId("d1-p2-l3");
  const radios = (name: string) => screen.queryByRole("radio", { name });
  const prompt = () => screen.queryByTestId("new-session-first-prompt");
  const sentTo = (mock: ReturnType<typeof createMockApi>, calls: unknown[][]) => {
    mock.api.orchestrator.createSession = async (where, kind, options) => {
      calls.push([where.location, kind, options]);
      return "s-new" as SessionId;
    };
  };

  it("opens on Details with a locationId, naming project, worktree, branch and daemon", async () => {
    await show(createMockApi(), { locationId: L3 });
    expect(screen.getByText("project-12 / feature-3")).toBeTruthy();
    expect(screen.getByText(/feature\/3 · /)).toBeTruthy();
    expect(screen.getByTestId("new-session-agent")).toBeTruthy();
    expect(screen.queryByTestId("new-session-picker")).toBeNull();
    expect(screen.queryByTestId("new-session-next")).toBeNull();
  });

  it("opens on the Picker without one, and moves to Details with Next and Enter", async () => {
    await show(createMockApi(), { preferredLocationId: L3 });
    expect(screen.getByTestId("new-session-picker")).toBeTruthy();
    expect(screen.queryByTestId("new-session-start")).toBeNull();
    await next();
    expect(screen.getByText("project-12 / feature-3")).toBeTruthy();
    expect(screen.queryByTestId("new-session-picker")).toBeNull();
    await act(async () => fireEvent.press(screen.getByTestId("new-session-change")));
    await act(async () => fireEvent(screen.getByTestId("new-session-location-search"), "submitEditing"));
    expect(screen.getByTestId("new-session-start")).toBeTruthy();
  });

  it("Enter and Next do nothing on the Picker while the checked worktree is gone", async () => {
    const mock = createMockApi();
    mock.control.pushChange({ kind: "daemon-status", daemonId: daemonId("d1"), status: "offline" });
    await show(mock, { locationId: L3 });
    await act(async () => fireEvent.press(screen.getByTestId("new-session-change")));
    expect(screen.getByTestId("new-session-next")).toBeDisabled();
    await act(async () => fireEvent(screen.getByTestId("new-session-location-search"), "submitEditing"));
    expect(screen.getByTestId("new-session-picker")).toBeTruthy();
  });

  it("Change returns to the Picker with the pick kept, and Next to Details with it", async () => {
    await show(createMockApi(), { locationId: L3 });
    await act(async () => fireEvent.press(screen.getByTestId("new-session-change")));
    expect(checked3()).toBe(true);
    await act(async () => fireEvent.press(row("d2-p1-l4")));
    await next();
    expect(screen.getByText("project-21 / feature-4")).toBeTruthy();
  });
  const checked3 = () => row("d1-p2-l3").props.accessibilityState?.checked;

  it("keeps the kind and the mode across Change and Next", async () => {
    await show(createMockApi(), { locationId: L3 });
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "codex" })));
    await act(async () => fireEvent.press(screen.getByTestId("new-session-change")));
    await next();
    expect(screen.getByRole("radio", { name: "codex" }).props.accessibilityState?.checked).toBe(true);
  });

  it("waits for a worktree the feed does not have yet, then shows Details", async () => {
    const mock = createMockApi();
    await show(mock, { locationId: locationId("new-wt") });
    expect(screen.getByText("Waiting for the new worktree to appear…")).toBeTruthy();
    expect(screen.queryByTestId("new-session-change")).toBeNull();
    expect(screen.getByRole("button", { name: "Start" })).toBeDisabled();
    const snap = await mock.api.orchestrator.getSnapshot();
    const base = snap.locations.find((l) => l.id === L3)!;
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "location", value: { ...base, id: locationId("new-wt"), name: "wt-new", branch: "wt-new" } } }));
    expect(screen.getByText("project-12 / wt-new")).toBeTruthy();
    expect(screen.queryByText("Waiting for the new worktree to appear…")).toBeNull();
  });

  it("says the worktree is gone when its daemon is offline, and offers Change but not Start", async () => {
    const mock = createMockApi();
    mock.control.pushChange({ kind: "daemon-status", daemonId: daemonId("d1"), status: "offline" });
    await show(mock, { locationId: L3 });
    expect(screen.getByText(/not reachable now/)).toBeTruthy();
    expect(screen.queryByTestId("new-session-agent")).toBeNull();
    expect(screen.getByRole("button", { name: "Start" })).toBeDisabled();
    await act(async () => fireEvent.press(screen.getByTestId("new-session-change")));
    expect(screen.getByTestId("new-session-picker")).toBeTruthy();
  });

  it("says no daemon is online on Details, without Change", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    mock.control.pushBatch(snap.daemons.map((d) => ({ kind: "daemon-status", daemonId: d.id, status: "offline" }) as const));
    await show(mock, { locationId: L3 });
    expect(screen.getByText("No daemon is online. Start one to create a session.")).toBeTruthy();
    expect(screen.queryByTestId("new-session-change")).toBeNull();
  });

  it("keeps Start disabled until the providers and settings answered", async () => {
    const mock = createMockApi();
    let answer: () => void = () => undefined;
    const real = mock.api.orchestrator.listProviders;
    mock.api.orchestrator.listProviders = (d) => new Promise((resolve) => (answer = () => void real(d).then(resolve)));
    await show(mock, { locationId: L3 });
    expect(screen.getByRole("button", { name: "Start" })).toBeDisabled();
    await act(async () => answer());
    expect(screen.getByRole("button", { name: "Start" }).props.accessibilityState?.disabled).toBeFalsy();
  });

  it("holds Terminal only when the daemon offers no providers", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.listProviders = async () => [];
    await show(mock, { locationId: L3 });
    expect(screen.getAllByRole("radio")).toHaveLength(1);
    expect(radios("Terminal")).toBeTruthy();
  });

  it("starts a terminal in the fixed worktree with no mode and no prompt field", async () => {
    const { mock, created } = await show(createMockApi(), { locationId: L3 });
    const calls: unknown[][] = [];
    sentTo(mock, calls);
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "Terminal" })));
    expect(screen.queryByTestId("new-session-mode")).toBeNull();
    expect(prompt()).toBeNull();
    await start();
    expect(calls).toEqual([["d1-p2-l3", "terminal", undefined]]);
    expect(created).toEqual(["s-new"]);
  });

  it("offers a first prompt to every agent, sends a typed one exactly and a blank one not", async () => {
    const { mock } = await show(createMockApi(), { locationId: L3 });
    const calls: unknown[][] = [];
    sentTo(mock, calls);
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "codex" })));
    expect(prompt()).toBeTruthy();
    await act(async () => fireEvent.changeText(prompt()!, "  fix it  "));
    await start();
    await act(async () => fireEvent.changeText(prompt()!, "   "));
    await start();
    expect(calls).toEqual([
      ["d1-p2-l3", { provider: "codex" }, { prompt: "  fix it  " }],
      ["d1-p2-l3", { provider: "codex" }, undefined],
    ]);
  });

  it("prefills the first prompt of a new worktree, and drops it when another worktree is picked", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.renderPromptTemplate = async () => "Work on it";
    await show(mock, { locationId: L3, firstPrompt: { daemon: daemonId("d1"), project: "d1-p2" as never } });
    expect(prompt()!.props.value).toBe("Work on it");
    await act(async () => fireEvent.press(screen.getByTestId("new-session-change")));
    await act(async () => fireEvent.press(row("d2-p1-l4")));
    await next();
    expect(prompt()!.props.value).toBe("");
  });

  it("brings the prefilled prompt back when the new worktree is picked again (review A F2)", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.renderPromptTemplate = async () => "Work on it";
    await show(mock, { locationId: L3, firstPrompt: { daemon: daemonId("d1"), project: "d1-p2" as never } });
    await act(async () => fireEvent.press(screen.getByTestId("new-session-change")));
    await act(async () => fireEvent.press(row("d2-p1-l4")));
    await next();
    expect(prompt()!.props.value).toBe("");
    await act(async () => fireEvent.press(screen.getByTestId("new-session-change")));
    await act(async () => fireEvent.press(row("d1-p2-l3")));
    await next();
    expect(prompt()!.props.value).toBe("Work on it");
  });

  it("does not put a template that renders late into another worktree's prompt (review A F1)", async () => {
    const mock = createMockApi();
    let render: (text: string) => void = () => undefined;
    mock.api.orchestrator.renderPromptTemplate = () => new Promise<string>((resolve) => (render = resolve));
    await show(mock, { locationId: L3, firstPrompt: { daemon: daemonId("d1"), project: "d1-p2" as never } });
    await act(async () => fireEvent.press(screen.getByTestId("new-session-change")));
    await act(async () => fireEvent.press(row("d2-p1-l4")));
    await next();
    await act(async () => render("Work on it"));
    expect(prompt()!.props.value).toBe("");
  });

  it("keeps a typed first prompt when another worktree is picked", async () => {
    const mock = createMockApi();
    await show(mock, { locationId: L3 });
    await act(async () => fireEvent.changeText(prompt()!, "mine"));
    await act(async () => fireEvent.press(screen.getByTestId("new-session-change")));
    await act(async () => fireEvent.press(row("d2-p1-l4")));
    await next();
    expect(prompt()!.props.value).toBe("mine");
  });

  it("keeps the form after a refusal, on Details", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.createSession = () => Promise.reject(new ApiError("refused", "not_authorized"));
    await show(mock, { locationId: L3 });
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "codex" })));
    await act(async () => fireEvent.changeText(prompt()!, "keep me"));
    await start();
    expect(screen.getByRole("alert")).toHaveTextContent("You may not use this daemon.");
    expect(prompt()!.props.value).toBe("keep me");
    expect(screen.getByRole("radio", { name: "codex" }).props.accessibilityState?.checked).toBe(true);
    await act(async () => fireEvent.press(screen.getByTestId("new-session-change")));
    await next();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("disables Cancel, Change and the form while a start runs, and does not dismiss", async () => {
    const mock = createMockApi();
    mock.api.orchestrator.createSession = () => new Promise(() => undefined);
    const { dismissed } = await show(mock, { locationId: L3 });
    await start();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Change" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Start" })).toBeDisabled();
    expect(screen.getByRole("radio", { name: "codex" }).props.accessibilityState?.disabled).toBe(true);
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Cancel" })));
    expect(dismissed).not.toHaveBeenCalled();
  });

  it("cancels without starting anything", async () => {
    const { created, dismissed } = await show(createMockApi(), { locationId: L3 });
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Cancel" })));
    expect(dismissed).toHaveBeenCalledTimes(1);
    expect(created).toEqual([]);
  });
});

// 2310 M2 (FR-006 to FR-009): what the redesigned Picker leaves to the dialog: Next only on a usable
// worktree, and the "+ New worktree…" link for the selected (or only) project.
describe("NewSessionDialog Picker rules", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  const missing = (mock: ReturnType<typeof createMockApi>, ...ids: string[]) =>
    mock.api.orchestrator.getSnapshot().then((snap) => mock.control.pushBatch(snap.locations.filter((l) => ids.includes(l.id)).map((l) => ({ kind: "upsert", entity: { type: "location", value: { ...l, status: "missing" } } }) as const)));

  it("preselects past an unusable selected worktree and keeps it listed, unselectable", async () => {
    const mock = createMockApi();
    await missing(mock, "d1-p2-l3");
    await show(mock, { preferredLocationId: locationId("d1-p2-l3"), openSession: sessionId("d2-p1-l4-s1") });
    expect(rowChecked("d2-p1-l4")).toBe(true);
    expect(row("d1-p2-l3").props.accessibilityState).toMatchObject({ checked: false, disabled: true });
    await next();
    expect(screen.getByText("project-21 / feature-4")).toBeTruthy();
  });

  it("disables Next with the no-worktree message when no worktree is usable, and Enter does nothing", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    await missing(mock, ...snap.locations.map((l) => l.id));
    await show(mock);
    expect(screen.getByText(/No worktree can start a session now/)).toBeTruthy();
    expect(screen.getByTestId("new-session-next")).toBeDisabled();
    await act(async () => fireEvent(screen.getByTestId("new-session-location-search"), "submitEditing"));
    expect(screen.getByTestId("new-session-picker")).toBeTruthy();
    expect(screen.queryByTestId("new-session-start")).toBeNull();
  });

  // A-F4: Start, like Next, never goes to a worktree that is missing or prunable.
  it("disables Start on a worktree that became unusable, and Start does nothing", async () => {
    const mock = createMockApi();
    await missing(mock, "d1-p2-l3");
    const { created } = await show(mock, { locationId: locationId("d1-p2-l3") });
    await act(async () => {});
    expect(screen.getByTestId("new-session-start")).toBeDisabled();
    await act(async () => fireEvent.press(screen.getByTestId("new-session-start")));
    expect(created).toEqual([]);
  });

  it("offers + New worktree… for the selected worktree's project, and hands it to the host", async () => {
    const onNewWorktree = jest.fn();
    await show(createMockApi(), { preferredLocationId: locationId("d1-p2-l3"), onNewWorktree });
    await act(async () => fireEvent.press(screen.getByTestId("new-session-new-worktree")));
    expect(onNewWorktree).toHaveBeenCalledWith(expect.objectContaining({ id: "d1-p2" }));
  });

  it("offers no link without a host that opens the flow", async () => {
    await show(createMockApi(), { preferredLocationId: locationId("d1-p2-l3") });
    expect(screen.queryByTestId("new-session-new-worktree")).toBeNull();
  });

  it("offers no link when nothing is selected and there are several projects", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    await missing(mock, ...snap.locations.map((l) => l.id));
    await show(mock, { onNewWorktree: jest.fn() });
    expect(screen.queryByTestId("new-session-new-worktree")).toBeNull();
  });

  it("offers a model for Claude Code only, Default preselected, and sends the pick (#1737)", async () => {
    const { mock } = await open();
    const calls: unknown[] = [];
    mock.api.orchestrator.createSession = async (_where, kind, options) => {
      calls.push([kind, options]);
      return "s-new" as SessionId;
    };
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "claude_code" })));
    expect(screen.getByTestId("new-session-model-select").props.accessibilityLabel).toBe("Model: Default");
    await act(async () => fireEvent.press(screen.getByTestId("new-session-model-select")));
    for (const option of ["default", "sonnet", "opus", "haiku", "-other"]) expect(screen.getByTestId(`new-session-model-select-${option}`)).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByTestId("new-session-model-select-opus")));
    expect(screen.getByTestId("new-session-model-select").props.accessibilityLabel).toBe("Model: Opus");
    for (const other of ["Terminal", "codex"]) {
      await act(async () => fireEvent.press(screen.getByRole("radio", { name: other })));
      expect(screen.queryByTestId("new-session-model-select")).toBeNull();
    }
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "claude_code" })));
    await start();
    expect(calls).toEqual([[{ provider: "claude_code" }, { permissionMode: "auto", model: "opus" }]]);
  });

  it("sends no model for Default, and a typed name through Other model… (#1737)", async () => {
    const { mock } = await open();
    const calls: unknown[] = [];
    mock.api.orchestrator.createSession = async (_where, kind, options) => {
      calls.push(options);
      return "s-new" as SessionId;
    };
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "claude_code" })));
    await start();
    await act(async () => fireEvent.press(screen.getByTestId("new-session-model-select")));
    await act(async () => fireEvent.press(screen.getByTestId("new-session-model-select--other")));
    await act(async () => fireEvent.changeText(screen.getByTestId("model-name-input"), "two words"));
    expect(screen.getByTestId("model-name-confirm")).toBeDisabled();
    await act(async () => fireEvent.changeText(screen.getByTestId("model-name-input"), "claude-opus-4-7"));
    await act(async () => fireEvent.press(screen.getByTestId("model-name-confirm")));
    expect(screen.getByTestId("new-session-model-select").props.accessibilityLabel).toBe("Model: Opus 4.7");
    await start();
    expect(calls).toEqual([{ permissionMode: "auto" }, { permissionMode: "auto", model: "claude-opus-4-7" }]);
  });
});
