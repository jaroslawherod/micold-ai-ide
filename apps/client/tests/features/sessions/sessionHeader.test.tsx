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
import { WithBar } from "../../support/bar";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("expo-router", () => require("../../support/mockRouter").expoRouter);

async function open(kind: "terminal" | "structured") {
  const mock = createMockApi();
  const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === kind)!;
  mock.api.orchestrator.readSession = async () => [];
  const { view } = renderWithApi(
    <SnapshotProvider>
      <WithBar>
        <SessionContent sessionId={s.id} />
      </WithBar>
    </SnapshotProvider>,
    mock,
  );
  await view;
  await act(async () => {});
  return s.id;
}

describe("session header", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  const bar = () => within(screen.getByTestId("top-app-bar"));
  const menu = () => act(async () => fireEvent.press(bar().getByTestId("session-menu")));

  it("puts a terminal session's Paste action in the bar's menu, pasting into its terminal", async () => {
    const id = await open("terminal");
    expect(bar().getByTestId("session-title")).toBeOnTheScreen();
    const pasted = jest.fn();
    let off: () => void = () => undefined;
    await act(async () => void (off = registerPaste(id, pasted)));
    await menu();
    await act(async () => fireEvent.press(screen.getByTestId("terminal-paste")));
    await act(async () => off());
    expect(pasted).toHaveBeenCalledTimes(1);
  });

  it("shows no Paste action while the terminal's view registered none", async () => {
    await open("terminal");
    await menu();
    expect(screen.queryByTestId("terminal-paste")).toBeNull();
  });

  it("shows no Paste action for an agent session", async () => {
    await open("structured");
    await menu();
    expect(screen.queryByTestId("terminal-paste")).toBeNull();
  });

  it("names Paste in Polish", async () => {
    localeStore.getState().setLocale("pl");
    const id = await open("terminal");
    let off: () => void = () => undefined;
    await act(async () => void (off = registerPaste(id, jest.fn())));
    await menu();
    expect(screen.getByText("Wklej")).toBeOnTheScreen();
    await act(async () => off());
  });

  async function withNav(kind: "terminal" | "structured") {
    const mock = createMockApi();
    const snap = await mock.api.orchestrator.getSnapshot();
    const s = snap.sessions.find((x) => x.kind === kind && !snap.locations.find((l) => l.id === x.locationId)?.isDefault)!;
    mock.api.orchestrator.readSession = async () => [];
    const onBack = jest.fn();
    const onOpenChanges = jest.fn();
    const { view } = renderWithApi(
      <SnapshotProvider>
        <WithBar>
          <SessionContent sessionId={s.id} onBack={onBack} onOpenChanges={onOpenChanges} />
        </WithBar>
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    const location = snap.locations.find((l) => l.id === s.locationId)!;
    const project = snap.projects.find((p) => p.id === location.projectId)!;
    return { onBack, onOpenChanges, location, project };
  }

  // 3069 T008: inside the desk the desk names what is shown; the session adds its actions only.
  it("publishes no path or title inside the desk", async () => {
    const mock = createMockApi();
    const s = (await mock.api.orchestrator.getSnapshot()).sessions.find((x) => x.kind === "terminal")!;
    mock.api.orchestrator.readSession = async () => [];
    await renderWithApi(
      <SnapshotProvider>
        <WithBar>
          <SessionContent sessionId={s.id} inDesk onBack={() => {}} />
        </WithBar>
      </SnapshotProvider>,
      mock,
    ).view;
    await act(async () => {});
    expect(bar().getByTestId("session-menu")).toBeTruthy();
    for (const id of ["session-title", "breadcrumb", "session-back"]) expect(screen.queryByTestId(id)).toBeNull();
  });

  it("shows a back arrow in place of the Overview text button", async () => {
    const { onBack } = await withNav("structured");
    const header = bar();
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

  it("puts the session's token use and End session in the bar's menu, and no rename", async () => {
    await withNav("structured");
    const header = bar();
    expect(header.queryByRole("button", { name: "End session" })).toBeNull();
    await act(async () => fireEvent.press(header.getByTestId("session-menu")));
    expect(screen.getByTestId("token-use-action")).toHaveTextContent(/Session token use/);
    expect(screen.queryByText("Rename worktree")).toBeNull();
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
        <WithBar>
          <SessionContent sessionId={s.id} />
        </WithBar>
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    await act(async () => fireEvent.press(screen.getByTestId("bar-details")));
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
        <WithBar>
          <SessionContent sessionId={s.id} />
        </WithBar>
      </SnapshotProvider>,
      mock,
    );
    await view;
    await act(async () => {});
    expect(within(screen.getByTestId("session-start-failure")).getByText("This session did not start: Claude Code isn't in micold-daemon:dev.")).toBeTruthy();
    await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "session", value: { ...s, state: "idle", startFailure: "stale" } } }));
    expect(screen.queryByTestId("session-start-failure")).toBeNull();
  });

  it("shows nothing for a session that received none", async () => {
    await open("terminal");
    expect(screen.queryByTestId("bar-details")).toBeNull();
  });
});
