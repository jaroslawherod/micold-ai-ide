// #2232 FR-005: the drawer builder the home page and Settings share: the New session FAB, the Overview
// destination and the sidebar, with the page's own controls.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import type { ShellDrawer } from "../../../../src/features/platform/shell/AppShell";
import { useShellDrawer, type ShellDrawerInput } from "../../../../src/features/platform/shell/useShellDrawer";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);

const input = (over: Partial<ShellDrawerInput> = {}): ShellDrawerInput => ({
  onList: true,
  open: undefined,
  view: "list",
  online: true,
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
    </>
  );
}

async function mountDrawer(args: ShellDrawerInput) {
  const rendered = renderWithApi(
    <SnapshotProvider>
      <Probe args={args} />
    </SnapshotProvider>,
    createMockApi(),
  );
  await rendered.view;
  await act(async () => {});
  return rendered;
}

describe("useShellDrawer", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("builds the home page's drawer: the Overview destination and New session go to the page, with the sidebar", async () => {
    const args = input({ modalOpen: true });
    await mountDrawer(args);
    fireEvent.press(screen.getByTestId("overview-destination"));
    expect(args.onOverview).toHaveBeenCalled();
    fireEvent.press(screen.getByTestId("new-session-fab"));
    expect(args.onNewSession).toHaveBeenCalled();
    expect(screen.getByTestId("sidebar-pane")).toBeTruthy();
    expect(built).toMatchObject({ view: "list", modalOpen: true, destinations: [{ id: "overview", selected: true }] });
    built?.onModalOpen();
    built?.onModalClose();
    expect(args.onModalOpen).toHaveBeenCalled();
    expect(args.onModalClose).toHaveBeenCalled();
  });
});
