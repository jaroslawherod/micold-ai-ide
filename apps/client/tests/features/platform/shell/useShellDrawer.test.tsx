// #2232 FR-005: the drawer builder the home page and Settings share: the New session FAB, the Overview
// destination and the sidebar, with the page's own controls.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import type { ShellDrawer } from "../../../../src/features/platform/shell/AppShell";
import { useShellDrawer, type ShellDrawerInput } from "../../../../src/features/platform/shell/useShellDrawer";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { WINDOW_KEY } from "../../../../src/features/coordination/desk/selection";
import { routerCalls } from "../../../support/mockRouter";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);

const input = (over: Partial<ShellDrawerInput> = {}): ShellDrawerInput => ({
  onList: true,
  open: undefined,
  view: "list",
  noDaemon: undefined,
  onNewSession: jest.fn(),
  onOverview: jest.fn(),
  onOpenSession: jest.fn(),
  onOpenChanges: jest.fn(),
  onOpenRuns: jest.fn(),
  modalOpen: false,
  onModalOpen: jest.fn(),
  onModalClose: jest.fn(),
  ...over,
});

let built: ShellDrawer | undefined;

function Probe({ args }: { args: ShellDrawerInput }) {
  const drawer = useShellDrawer(args);
  built = drawer;
  return (
    <>
      {drawer.fab}
      {drawer.header}
      {drawer.body}
      {drawer.footer}
      {drawer.railFoot}
    </>
  );
}

async function mountDrawer(args: ShellDrawerInput, mock = createMockApi()) {
  const rendered = renderWithApi(
    <SnapshotProvider>
      <Probe args={args} />
    </SnapshotProvider>,
    mock,
  );
  await rendered.view;
  await act(async () => {});
  return rendered;
}

describe("useShellDrawer", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("puts Coordinators first in the header and the rail, opening the desk on this window's coordinator (#2989 FR-013)", async () => {
    window.sessionStorage.setItem(WINDOW_KEY, "c2");
    await mountDrawer(input());
    expect(built!.destinations.map((d) => d.id)).toEqual(["coordinators", "overview"]);
    built!.destinations[0]!.onPress();
    await act(async () => void fireEvent.press(screen.getByTestId("coordinators-destination")));
    expect(routerCalls.push.mock.calls).toEqual([[{ pathname: "/coordinator", params: { id: "c2" } }], [{ pathname: "/coordinator", params: { id: "c2" } }]]);
    window.sessionStorage.clear();
  });

  it("counts on Coordinators what waits for the user on them, in the header and the rail", async () => {
    const mock = createMockApi();
    const { id } = await mock.api.orchestrator.createCoordinator("alpha", ["remote:github.com/acme-org/app"]);
    await mountDrawer(input(), mock);
    expect(screen.queryByTestId("coordinators-badge")).toBeNull();
    expect(built!.waits).toBeFalsy();
    for (const request_id of ["q1", "q2"])
      await act(async () => mock.control.pushChange({ kind: "upsert", entity: { type: "question", value: { request_id, coordinator: id, asker_session: "w1", asker_unit: "u1", subject: "Which base?", body: "", options: [], created_at: 1, escalated: true, status: "pending" } } }));
    expect(screen.getByTestId("coordinators-badge")).toHaveTextContent("2");
    expect(screen.getByLabelText("Coordinators, 2 items need you")).toBeTruthy();
    expect(built!.destinations[0]!.badge).toEqual({ count: 2, label: "2 items need you" });
    expect(built!.waits).toBe(true);
  });

  it("puts the status at the foot of the sidebar, and its mark at the foot of the rail (3069 FR-207)", async () => {
    await mountDrawer(input());
    expect(screen.getByTestId("desk-status-connection")).toHaveTextContent("Connected");
    expect(screen.getByTestId("desk-status-mark")).toBeTruthy();
  });

  it("builds the home page's drawer: the Overview destination and New session go to the page, with the sidebar", async () => {
    const args = input({ modalOpen: true });
    await mountDrawer(args);
    fireEvent.press(screen.getByTestId("overview-destination"));
    expect(args.onOverview).toHaveBeenCalled();
    fireEvent.press(screen.getByTestId("new-session-fab"));
    expect(args.onNewSession).toHaveBeenCalled();
    expect(screen.getByTestId("sidebar-pane")).toBeTruthy();
    expect(built).toMatchObject({ view: "list", modalOpen: true, destinations: [{ id: "coordinators" }, { id: "overview", selected: true }] });
    built?.onModalOpen();
    built?.onModalClose();
    expect(args.onModalOpen).toHaveBeenCalled();
    expect(args.onModalClose).toHaveBeenCalled();
  });
});
