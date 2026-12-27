// 2383 T035 (US4 scenarios 3 and 4, FR-011): the sidebar's "lost to OOM" marker with its dismiss
// action, and the "waiting for memory" badge; neither shows when the state is unset.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { buildFixture, createMockApi } from "@micold/protocol/mock";
import { SessionRowContent, sessionRowLabel } from "../../../../src/features/platform/sidebar/LocationRow";
import { Sidebar } from "../../../../src/features/platform/sidebar/Sidebar";
import { SnapshotProvider } from "../../../../src/features/platform/sidebar/SnapshotProvider";
import { sidebarTree } from "../../../../src/features/platform/sidebar/store";
import { localeStore } from "../../../../src/i18n/localeStore";
import { createTranslator } from "../../../../src/i18n/translator";
import { expandTree } from "../../../support/sidebar";
import { renderWithApi } from "../../../support/renderWithApi";

const base = sidebarTree(buildFixture())[0]!.projects[0]!.locations[0]!.sessions[0]!;
const row = (flags: { lostToOom?: boolean; waitingForMemory?: boolean }) => ({ ...base, session: { ...base.session, ...flags } });

describe("session row: lost to OOM and waiting for memory", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it("shows neither when unset", async () => {
    const { view } = renderWithApi(<SessionRowContent row={row({})} onDismissLostToOom={jest.fn()} />);
    await view;
    expect(screen.queryByTestId("session-lost-to-oom")).toBeNull();
    expect(screen.queryByTestId("session-waiting-memory")).toBeNull();
    expect(screen.queryByTestId("session-lost-to-oom-dismiss")).toBeNull();
  });

  it("shows the marker with a dismiss action that reports the row", async () => {
    const onDismiss = jest.fn();
    const model = row({ lostToOom: true });
    const { view } = renderWithApi(<SessionRowContent row={model} onDismissLostToOom={onDismiss} />);
    await view;
    expect(screen.getByTestId("session-lost-to-oom")).toHaveTextContent("Lost to an out-of-memory kill");
    await act(async () => fireEvent.press(screen.getByTestId("session-lost-to-oom-dismiss")));
    expect(onDismiss).toHaveBeenCalledWith(model);
  });

  it("shows the waiting badge for a session waiting for memory, and no marker", async () => {
    const { view } = renderWithApi(<SessionRowContent row={row({ waitingForMemory: true })} />);
    await view;
    expect(screen.getByTestId("session-waiting-memory")).toHaveTextContent("Waiting for memory");
    expect(screen.queryByTestId("session-lost-to-oom")).toBeNull();
  });

  it("has no dismiss action without a handler", async () => {
    const { view } = renderWithApi(<SessionRowContent row={row({ lostToOom: true })} />);
    await view;
    expect(screen.queryByTestId("session-lost-to-oom-dismiss")).toBeNull();
  });

  it("names the state in the row's label, in English and Polish", () => {
    const flagged = row({ lostToOom: true, waitingForMemory: true });
    expect(sessionRowLabel(flagged, createTranslator("en").t)).toMatch(/Waiting for memory, Lost to an out-of-memory kill$/);
    expect(sessionRowLabel(flagged, createTranslator("pl").t)).toMatch(/Czeka na pamięć, Utracona przez brak pamięci$/);
    expect(sessionRowLabel(row({}), createTranslator("en").t)).toBe(`${base.session.name}, Working`);
  });

  it("clears the marker in the sidebar when dismissed", async () => {
    const mock = createMockApi();
    const { view } = renderWithApi(
      <SnapshotProvider>
        <Sidebar />
      </SnapshotProvider>,
      mock,
    );
    await view;
    await expandTree();
    mock.control.setSessionMemoryState(base.session.id, { lostToOom: true });
    await act(async () => {});
    expect(screen.getAllByTestId("session-lost-to-oom")).toHaveLength(1);
    await act(async () => fireEvent.press(screen.getByTestId("session-lost-to-oom-dismiss")));
    await act(async () => {});
    expect(screen.queryByTestId("session-lost-to-oom")).toBeNull();
  });
});
