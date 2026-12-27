// 2174 T025 (US8 scenario 5, FR-029): a terminal session's Paste action sits in the session header
// row, beside its title, and pastes into that session's terminal; an agent session has none, nor a
// terminal whose view registered no paste (the native view; Review A M1b F5).
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import { SessionContent } from "../../../src/features/sessions/SessionContent";
import { SnapshotProvider } from "../../../src/features/platform/sidebar/SnapshotProvider";
import { registerPaste } from "../../../src/features/sessions/terminal/paste";
import { localeStore } from "../../../src/i18n/localeStore";
import { SESSION_LOW_HEIGHT } from "../../../src/theme/layout";
import { renderWithApi } from "../../support/renderWithApi";

async function open(kind: "terminal" | "structured") {
  const mock = createMockApi();
  const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === kind)!;
  mock.api.orchestrator.readSession = async () => [];
  const { view } = renderWithApi(
    <SnapshotProvider>
      <SessionContent sessionId={s.id} />
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return s.id;
}

describe("session header", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("puts a terminal session's Paste action in the header row, pasting into its terminal", async () => {
    const id = await open("terminal");
    const header = screen.getByTestId("session-header");
    expect(within(header).getByTestId("session-title")).toBeOnTheScreen();
    const pasted = jest.fn();
    let off: () => void = () => undefined;
    await act(async () => void (off = registerPaste(id, pasted)));
    await act(async () => fireEvent.press(within(header).getByRole("button", { name: "Paste" })));
    await act(async () => off());
    expect(pasted).toHaveBeenCalledTimes(1);
  });

  it("shows no Paste action while the terminal's view registered none", async () => {
    await open("terminal");
    expect(within(screen.getByTestId("session-header")).queryByRole("button", { name: "Paste" })).toBeNull();
  });

  it("shows no Paste action for an agent session", async () => {
    await open("structured");
    expect(within(screen.getByTestId("session-header")).queryByRole("button", { name: "Paste" })).toBeNull();
  });

  it("names Paste in Polish", async () => {
    localeStore.getState().setLocale("pl");
    const id = await open("terminal");
    let off: () => void = () => undefined;
    await act(async () => void (off = registerPaste(id, jest.fn())));
    expect(within(screen.getByTestId("session-header")).getByRole("button", { name: "Wklej" })).toBeOnTheScreen();
    await act(async () => off());
  });

  // 2174 T086 (US8 scenario 1, FR-006, FR-039): a back arrow, a breadcrumb whose parts open what
  // they name, and End session and Rename in an overflow menu.
  async function withNav(kind: "terminal" | "structured") {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    const s = snap.sessions.find((x) => x.kind === kind && !snap.locations.find((l) => l.id === x.locationId)?.isDefault)!;
    mock.api.orchestrator.readSession = async () => [];
    const onBack = jest.fn();
    const onOpenChanges = jest.fn();
    const { view } = renderWithApi(
      <SnapshotProvider>
        <SessionContent sessionId={s.id} onBack={onBack} onOpenChanges={onOpenChanges} />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    const location = snap.locations.find((l) => l.id === s.locationId)!;
    const project = snap.projects.find((p) => p.id === location.projectId)!;
    return { onBack, onOpenChanges, location, project };
  }

  it("shows a back arrow in place of the Overview text button", async () => {
    const { onBack } = await withNav("structured");
    const header = within(screen.getByTestId("session-header"));
    expect(header.queryByRole("button", { name: "Overview" })).toBeNull();
    await act(async () => fireEvent.press(header.getByTestId("session-back")));
    expect(onBack).toHaveBeenCalledTimes(1);
    expect(header.getByRole("button", { name: "Back to the Overview" })).toBeOnTheScreen();
  });

  it("shows project › worktree › session, the project opening the Overview and the worktree its Changes", async () => {
    const { onBack, onOpenChanges, location, project } = await withNav("structured");
    const crumb = within(screen.getByTestId("breadcrumb"));
    expect(crumb.getByRole("link", { name: project.name })).toBeOnTheScreen();
    expect(crumb.getByTestId("session-title")).toBeOnTheScreen();
    await act(async () => fireEvent.press(crumb.getByRole("link", { name: location.name })));
    expect(onOpenChanges).toHaveBeenCalledWith(location.id);
    await act(async () => fireEvent.press(crumb.getByRole("link", { name: project.name })));
    expect(onBack).toHaveBeenCalledTimes(1);
  });

  const height = (px: number) => act(async () => fireEvent(screen.getByTestId("session-content"), "layout", { nativeEvent: { layout: { x: 0, y: 0, width: 500, height: px } } }));

  it("leaves very little height on the desk to an agent session's message box (3030 FR-005)", async () => {
    await open("structured");
    await height(SESSION_LOW_HEIGHT);
    expect(screen.getByTestId("session-header")).toBeTruthy();
    await height(SESSION_LOW_HEIGHT - 1);
    expect(screen.queryByTestId("session-header")).toBeNull();
    await height(SESSION_LOW_HEIGHT);
    expect(screen.getByTestId("session-header")).toBeTruthy();
  });

  it("stays in little height with a way back, and on a terminal session (3030)", async () => {
    await withNav("structured");
    await height(100);
    expect(screen.getByTestId("session-back")).toBeTruthy();
    await screen.unmount();
    await open("terminal");
    await height(100);
    expect(screen.getByTestId("session-header")).toBeTruthy();
  });

  it("puts Rename and End session in an overflow menu, not in the header row", async () => {
    await withNav("structured");
    const header = within(screen.getByTestId("session-header"));
    expect(header.queryByRole("button", { name: "End session" })).toBeNull();
    await act(async () => fireEvent.press(header.getByTestId("session-menu")));
    expect(screen.getByTestId("rename-session-action")).toBeOnTheScreen();
    await act(async () => fireEvent.press(screen.getByTestId("end-session-action")));
    expect(screen.getByTestId("end-session-dialog")).toBeOnTheScreen();
  });
});

// #2175 T107a (US13, FR-047): the session view lists the names of the allowlisted variables it
// received, never values, and nothing when it received none.
describe("received environment names", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("lists the names the session received", async () => {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "terminal")!;
    mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...s, envReceived: ["SECRET_PROBE", "OTHER"] } } });
    mock.api.orchestrator.readSession = async () => [];
    const { view } = renderWithApi(
      <SnapshotProvider>
        <SessionContent sessionId={s.id} />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    expect(screen.getByTestId("session-env-received")).toHaveTextContent("Environment received: SECRET_PROBE, OTHER");
  });

  // #2205: a failed start said only "Error"; the daemon's reason is shown with it.
  it("says why a session in error did not start, and nothing for a running one", async () => {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "terminal")!;
    mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...s, state: "error", startFailure: "Claude Code isn't in micold-daemon:dev." } } });
    mock.api.orchestrator.readSession = async () => [];
    const { view } = renderWithApi(
      <SnapshotProvider>
        <SessionContent sessionId={s.id} />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    expect(screen.getByTestId("session-start-failure")).toHaveTextContent("This session did not start: Claude Code isn't in micold-daemon:dev.");
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...s, state: "idle", startFailure: "stale" } } }));
    expect(screen.queryByTestId("session-start-failure")).toBeNull();
  });

  it("shows nothing for a session that received none", async () => {
    await open("terminal");
    expect(screen.queryByTestId("session-env-received")).toBeNull();
  });
});
