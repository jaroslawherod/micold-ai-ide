// StateIndicator, LocationRow and Sidebar (US2 scenarios 1, 4, 6; FR-010, FR-011, FR-019; Edge Cases).
import React from "react";
import { Animated, AccessibilityInfo } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { buildFixture, createMockApi } from "@micold/protocol/mock";
import { StateIndicator } from "../../../../src/ui/StateIndicator";
import { SessionRowContent, WorktreeRowContent, sessionRowLabel, worktreeLabel } from "../../../../src/features/platform/sidebar/LocationRow";
import { createTranslator } from "../../../../src/i18n/translator";
import { expandTree } from "../../../support/sidebar";
import { Sidebar } from "../../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { sidebarTree } from "../../../../src/features/platform/sidebar/store";
import { renderWithApi } from "../../../support/renderWithApi";

const flush = () => act(async () => {});

function reduceMotion(on: boolean) {
  jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(on);
}

describe("StateIndicator", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));
  afterEach(() => jest.restoreAllMocks());

  it("differs by glyph and text for every state, not by colour alone", async () => {
    reduceMotion(true);
    const seen = new Set<string>();
    for (const state of ["working", "waiting", "idle", "error", "stopped"] as const) {
      const { view } = renderWithApi(<StateIndicator state={state} />);
      await view;
      await flush();
      const glyph = screen.getByTestId("state-glyph").props.children as string;
      const text = screen.getByTestId("state-text").props.children as string;
      seen.add(`${glyph}|${text}`);
      expect(new Set([...seen].map((s) => s.split("|")[0])).size).toBe(seen.size);
      await screen.unmount();
    }
    expect(seen.size).toBe(5);
  });

  it("pulses while working, and changes without animation under reduced motion", async () => {
    const loop = jest.spyOn(Animated, "loop");
    reduceMotion(false);
    const { view } = renderWithApi(<StateIndicator state="working" />);
    await view;
    await flush();
    expect(loop).toHaveBeenCalledTimes(1);
    await screen.unmount();
    loop.mockClear();
    reduceMotion(true);
    const second = renderWithApi(<StateIndicator state="working" />);
    await second.view;
    await flush();
    expect(loop).not.toHaveBeenCalled();
    expect(screen.getByTestId("state-text")).toHaveTextContent("Working");
  });

  it("follows a reduced-motion change while shown", async () => {
    reduceMotion(false);
    let listener: (on: boolean) => void = () => {};
    jest.spyOn(AccessibilityInfo, "addEventListener").mockImplementation((_e, cb) => {
      listener = cb as (on: boolean) => void;
      return { remove: jest.fn() } as never;
    });
    const loop = jest.spyOn(Animated, "loop");
    const { view } = renderWithApi(<StateIndicator state="working" />);
    await view;
    await flush();
    loop.mockClear();
    await act(async () => listener(true));
    await act(async () => listener(false));
    expect(loop).toHaveBeenCalledTimes(1);
  });
});

describe("worktree and session rows", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    reduceMotion(true);
  });
  afterEach(() => jest.restoreAllMocks());
  const row = sidebarTree(buildFixture())[0]!.projects[0]!.locations[0]!;
  const t = createTranslator("en").t;

  it("truncates a long name to one line and keeps the full text in its label", async () => {
    const long = { ...row, location: { ...row.location, isDefault: false, name: "a-very-long-worktree-name-".repeat(6) } };
    const { view } = renderWithApi(<WorktreeRowContent row={long} stale={false} />);
    await view;
    expect(screen.getByTestId("location-name").props.numberOfLines).toBe(1);
    expect(worktreeLabel(long, false, t)).toContain(long.location.name);
    expect(worktreeLabel(long, true, t)).toContain("last known");
  });

  // 2310 T008 (FR-001, FR-002): the New session action, named for the worktree in either language.
  it("shows a New session button named for the worktree, which opens it", async () => {
    const onNewSession = jest.fn();
    const { view } = renderWithApi(<WorktreeRowContent row={row} stale={false} onNewSession={onNewSession} />);
    await view;
    await act(async () => fireEvent.press(screen.getByLabelText("New session in default worktree")));
    expect(onNewSession).toHaveBeenCalledWith(row);
    expect(screen.getByTestId("location-new-session").props.focusable).toBe(false);
  });

  it("has no New session button when stale or unwired", async () => {
    const { view } = renderWithApi(
      <>
        <WorktreeRowContent row={row} stale onNewSession={jest.fn()} />
        <WorktreeRowContent row={row} stale={false} />
      </>,
    );
    await view;
    expect(screen.queryByTestId("location-new-session")).toBeNull();
  });

  it("names the New session button in Polish", async () => {
    localeStore.getState().setLocale("pl");
    const { view } = renderWithApi(<WorktreeRowContent row={row} stale={false} onNewSession={jest.fn()} />);
    await view;
    expect(screen.getByLabelText("Nowa sesja w domyślny worktree")).toBeTruthy();
  });

  it("shows a session's state indicator first, its kind as text", async () => {
    const { view } = renderWithApi(
      <>
        <SessionRowContent row={row.sessions[0]!} />
        <SessionRowContent row={row.sessions[1]!} />
      </>,
    );
    await view;
    expect(screen.getByText("Terminal")).toBeTruthy();
    expect(screen.getByText("Structured")).toBeTruthy();
    expect(screen.getAllByTestId("state-text")).toHaveLength(2);
  });

  it("labels a session with its name and state, in English and Polish", () => {
    expect(sessionRowLabel(row.sessions[0]!, t)).toBe(`${row.sessions[0]!.session.name}, Working`);
    expect(sessionRowLabel(row.sessions[0]!, createTranslator("pl").t)).toBe(`${row.sessions[0]!.session.name}, Pracuje`);
  });
});

describe("Sidebar", () => {
  beforeEach(() => {
    localeStore.getState().setLocale("en");
    reduceMotion(true);
  });
  afterEach(() => jest.restoreAllMocks());

  it("lists every daemon, project, worktree and session of the fixture under its parents", async () => {
    const { view } = renderWithApi(
      <SnapshotProvider>
        <Sidebar />
      </SnapshotProvider>,
    );
    await view;
    await flush();
    await expandTree();
    expect(screen.getAllByTestId("daemon-header")).toHaveLength(2);
    expect(screen.getAllByTestId("project-header")).toHaveLength(6);
    expect(screen.getAllByTestId("location-row")).toHaveLength(30);
    expect(screen.getAllByTestId("session-row")).toHaveLength(64);
    expect(screen.getByText("workstation")).toBeTruthy();
  });

  it("selects a worktree when pressed", async () => {
    const { view } = renderWithApi(
      <SnapshotProvider>
        <Sidebar />
      </SnapshotProvider>,
    );
    await view;
    await flush();
    const second = screen.getAllByTestId("location-row")[1]!;
    await fireEvent.press(second);
    expect(screen.getAllByTestId("location-row")[1]!.props.accessibilityState).toMatchObject({ selected: true });
  });

  it("shows a loading message, then a message for an empty list", async () => {
    const mock = createMockApi();
    let resolve: (s: ReturnType<typeof buildFixture>) => void = () => {};
    mock.api.orchestrator.getSnapshot = () => new Promise((r) => (resolve = r));
    const { view } = renderWithApi(
      <SnapshotProvider>
        <Sidebar />
      </SnapshotProvider>,
      mock,
    );
    await view;
    expect(screen.getByText("Loading projects…")).toBeTruthy();
    await act(async () => resolve({ seq: 0, daemons: [], projects: [], locations: [], sessions: [] }));
    expect(screen.getByTestId("sidebar-no-daemon")).toHaveTextContent("Waiting for Micold's workspace");
  });

  it("says so for a daemon with no projects, and when the list cannot be loaded", async () => {
    const mock = createMockApi();
    const snap = buildFixture();
    mock.api.orchestrator.getSnapshot = async () => ({ ...snap, daemons: [snap.daemons[0]!], projects: [] });
    const { view } = renderWithApi(
      <SnapshotProvider>
        <Sidebar />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await flush();
    expect(screen.getByText("No projects on this daemon.")).toBeTruthy();
    await screen.unmount();
    const failing = createMockApi();
    failing.api.orchestrator.getSnapshot = () => Promise.reject(new Error("down"));
    const second = renderWithApi(
      <SnapshotProvider>
        <Sidebar />
      </SnapshotProvider>,
      failing,
    );
    await second.view;
    await flush();
    expect(screen.getByRole("alert")).toHaveTextContent("The projects could not be loaded.");
  });
});
