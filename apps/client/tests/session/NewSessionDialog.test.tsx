// #2061 T024: the new-session dialog: kinds from the daemon plus Terminal, disabled with a reason when
// no daemon is online, a daemon refusal shown translated with the form left open; en and pl.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ApiError, daemonId, locationId, sessionId, type LocationId, type SessionId } from "@micold/protocol";
import { createMockApi } from "@micold/protocol/mock";
import { NewSessionDialog } from "../../src/features/session/NewSessionDialog";
import { SnapshotProvider } from "../../src/features/sidebar/SnapshotProvider";
import { localeStore } from "../../src/i18n/localeStore";
import { buildTheme } from "../../src/theme/buildTheme";
import { renderWithApi } from "../support/renderWithApi";

async function open(mock = createMockApi(), where: { locationId?: LocationId; preferredLocationId?: LocationId; openSession?: SessionId } = {}) {
  const created: SessionId[] = [];
  const dismissed = jest.fn();
  const { view } = renderWithApi(
    <SnapshotProvider>
      <NewSessionDialog visible locationId={where.locationId} preferredLocationId={where.preferredLocationId} openSession={where.openSession} onDismiss={dismissed} onCreated={(id) => created.push(id)} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return { mock, created, dismissed };
}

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

  it("offers Structured only for a provider that supports it, checked, and starts it structured (#2061 T053, #2205)", async () => {
    const { mock, created } = await open();
    const calls: unknown[] = [];
    mock.api.orchestrator.createSession = async (_where, kind, options) => {
      calls.push([kind, options]);
      return "s-new" as SessionId;
    };
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "Terminal" })));
    expect(screen.queryByRole("checkbox", { name: "Structured transcript" })).toBeNull();
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "codex" })));
    expect(screen.queryByRole("checkbox", { name: "Structured transcript" })).toBeNull();
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "claude_code" })));
    const box = screen.getByRole("checkbox", { name: "Structured transcript" });
    expect(box.props.accessibilityState).toMatchObject({ checked: true });
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Start" })));
    expect(calls).toEqual([[{ provider: "claude_code" }, { structured: true }]]);
    // Unchecked, it starts in a terminal.
    await act(async () => fireEvent.press(box));
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Start" })));
    expect(calls[1]).toEqual([{ provider: "claude_code" }, undefined]);
    expect(created).toEqual(["s-new", "s-new"]);
  });

  it("names the Structured choice in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await open();
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "claude_code" })));
    expect(screen.getByRole("checkbox", { name: "Transkrypcja strukturalna" })).toBeTruthy();
  });

  it("is disabled with a reason when no daemon is online", async () => {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    mock.control.pushBatch(snap.daemons.map((d) => ({ kind: "daemon-status", daemonId: d.id, status: "offline" }) as const));
    await open(mock);
    expect(screen.getByText("No daemon is online. Start one to create a session.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Start" })).toBeDisabled();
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
  const locations = () => screen.getAllByRole("radio").map((r) => r.props.accessibilityLabel as string).filter((l) => l.includes(" / "));

  it("preselects the selected worktree", async () => {
    await open(createMockApi(), { preferredLocationId: locationId("d1-p2-l3") });
    expect(checked("project-12 / feature-3")).toBe(true);
  });

  it("falls back to the first online location when the selected worktree's daemon is offline (review A F1)", async () => {
    const mock = createMockApi();
    mock.control.pushChange({ kind: "daemon-status", daemonId: daemonId("d1"), status: "offline" });
    await open(mock, { preferredLocationId: locationId("d1-p2-l3") });
    expect(screen.queryByText(/not reachable now/)).toBeNull();
    expect(screen.queryByRole("radio", { name: "project-12 / feature-3" })).toBeNull();
    expect(checked(locations()[0]!)).toBe(true);
    expect(screen.getByRole("button", { name: "Start" }).props.accessibilityState?.disabled).toBeFalsy();
  });

  it("preselects the worktree of the open session when none is selected", async () => {
    await open(createMockApi(), { openSession: sessionId("d2-p1-l4-s1") });
    expect(checked("project-21 / feature-4")).toBe(true);
  });

  it("prefers the selected worktree to the open session's", async () => {
    await open(createMockApi(), { preferredLocationId: locationId("d1-p2-l3"), openSession: sessionId("d2-p1-l4-s1") });
    expect(checked("project-12 / feature-3")).toBe(true);
  });

  it("preselects the first online location with neither", async () => {
    await open();
    expect(checked("project-11 / default worktree")).toBe(true);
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
    await open(createMockApi(), { preferredLocationId: locationId("d1-p2-l3") });
    expect(locations()).toHaveLength(30);
    const search = screen.getByLabelText("Search locations");
    await act(async () => fireEvent.changeText(search, "PROJECT-12"));
    expect(locations()).toEqual(["project-12 / default worktree", "project-12 / feature-2", "project-12 / feature-3", "project-12 / feature-4", "project-12 / feature-5"]);
    await act(async () => fireEvent.changeText(search, "DEFAULT worktree"));
    expect(locations()).toContain("project-12 / default worktree");
    await act(async () => fireEvent.changeText(search, "Feature-3"));
    expect(locations()).toHaveLength(6);
    await act(async () => fireEvent.changeText(search, "feature/4"));
    // The checked location stays listed, first, when the search hides it.
    expect(locations()).toHaveLength(7);
    expect(locations()[0]).toBe("project-12 / feature-3");
    await act(async () => fireEvent.changeText(search, "nothing like it"));
    expect(locations()).toEqual(["project-12 / feature-3"]);
    expect(screen.getByText("No location matches.")).toBeTruthy();
  });

  it("starts where the checked row shows, never at a location the search hid (review A F2)", async () => {
    const { mock } = await open(createMockApi(), { preferredLocationId: locationId("d1-p2-l3") });
    const calls: unknown[] = [];
    mock.api.orchestrator.createSession = async (where) => {
      calls.push(where.location);
      return "s-new" as SessionId;
    };
    await act(async () => fireEvent.changeText(screen.getByLabelText("Search locations"), "project-21"));
    expect(checked("project-12 / feature-3")).toBe(true);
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
