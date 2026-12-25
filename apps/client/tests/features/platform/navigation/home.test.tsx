// The quick switcher on the home screen (#2061 US4 scenario 2): the header button opens it, and the
// picked session opens in the pane.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import Index from "../../../../app/(app)/sessions";
import { localeStore } from "../../../../src/i18n/localeStore";
import { createMockApi } from "@micold/protocol/mock";
import { resetSidebarState, seenSessions, usePickedWorktree } from "../../../../src/features/platform/sidebar/sidebarState";
import { loadPage, routerCalls } from "../../../support/mockRouter";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
beforeEach(() => {
  loadPage();
  resetSidebarState();
});

it("opens from the header and shows the picked session", async () => {
  localeStore.getState().setLocale("en");
  const { view } = renderWithApi(<Index />);
  await view;
  await act(async () => {});
  expect(screen.getAllByTestId("overview-card").length).toBeGreaterThan(0);
  await fireEvent.press(screen.getByTestId("quick-switcher-open"));
  await fireEvent.changeText(screen.getByTestId("quick-switcher-field"), "default");
  await fireEvent(screen.getByTestId("quick-switcher-field"), "submitEditing");
  await act(async () => {});
  expect(screen.queryByTestId("overview-card")).toBeNull();
});

// #2061 T089, T090: the open session's row is selected, its header shows where it is, and the status
// bar counts daemons, sessions and attention, in both languages.
it("shows the breadcrumb, marks the open row and counts in the status bar", async () => {
  localeStore.getState().setLocale("en");
  const { view, mock } = renderWithApi(<Index />);
  await view;
  await act(async () => {});
  const snap = await mock.api.orchestrator.getSnapshot();
  const online = snap.daemons.filter((d) => d.status === "online").length;
  expect(screen.getByTestId("status-bar-0")).toHaveTextContent("Connected");
  expect(screen.getByTestId("status-bar-1")).toHaveTextContent(`Daemons online: ${online} of ${snap.daemons.length}`);
  expect(screen.getByTestId("status-bar-2")).toHaveTextContent(`Sessions: ${snap.sessions.length}`);
  // Waiting or flagged (2174 FR-002); no session is open yet.
  expect(screen.getByTestId("need-you-jump")).toHaveTextContent(`Need you: ${snap.sessions.filter((s) => s.state === "waiting" || s.attention).length}`);
  await fireEvent.press(screen.getAllByTestId("session-row")[0]!);
  await act(async () => {});
  expect(screen.getByTestId("breadcrumb")).toHaveProp("accessibilityLabel", expect.stringMatching(/^In .*project-\d+ \/ default worktree$/));
  // The open session is the tree's current row, marked by its fill (2174 M4a); `aria-selected` stays the worktree's.
  const fill = (i: number) => StyleSheet.flatten(screen.getAllByTestId("session-row")[i]!.props.style).backgroundColor;
  expect(fill(0)).toBeDefined();
  expect(fill(1)).toBeUndefined();
  await act(async () => localeStore.getState().setLocale("pl"));
  expect(screen.getByTestId("status-bar-2")).toHaveTextContent(`Sesje: ${snap.sessions.length}`);
  expect(screen.getByTestId("breadcrumb")).toHaveProp("accessibilityLabel", expect.stringMatching(/^W: /));
});

// Review B F2: connected but no snapshot yet, only the connection is shown, not zero counts.
it("shows only the connection while the first snapshot is pending", async () => {
  localeStore.getState().setLocale("en");
  const mock = createMockApi();
  mock.api.orchestrator.getSnapshot = () => new Promise(() => undefined);
  const { view } = renderWithApi(<Index />, mock);
  await view;
  await act(async () => {});
  expect(screen.getByTestId("status-bar-0")).toHaveTextContent("Connected");
  expect(screen.queryByTestId("status-bar-1")).toBeNull();
});

// Review B F3 reverted: a new session may be opened before the snapshot lists it.
it("does not replace to the Overview for a ?session id not yet in the snapshot", async () => {
  localeStore.getState().setLocale("en");
  loadPage({ session: "not-yet-listed" });
  const { view } = renderWithApi(<Index />);
  await view;
  await act(async () => {});
  expect(routerCalls.replace).not.toHaveBeenCalled();
});

// #2098 review A3: any route to a session (here the quick switcher) replaces the Changes view.
it("closes the Changes view when the switcher opens a session", async () => {
  localeStore.getState().setLocale("en");
  const { view } = renderWithApi(<Index />);
  await view;
  await act(async () => {});
  await fireEvent.press(screen.getAllByTestId("location-changes")[0]!);
  await act(async () => {});
  expect(screen.getByTestId("changes-view")).toBeTruthy();
  expect(screen.getByText("Changes of default worktree")).toBeTruthy();
  await fireEvent.press(screen.getByTestId("quick-switcher-open"));
  await fireEvent.changeText(screen.getByTestId("quick-switcher-field"), "default");
  await fireEvent(screen.getByTestId("quick-switcher-field"), "submitEditing");
  await act(async () => {});
  expect(screen.queryByTestId("changes-view")).toBeNull();
});

// 2198 M1 (FR-003): a worktree picked in the tree is kept until a session opens elsewhere.
it("clears the picked worktree when a session is opened", async () => {
  localeStore.getState().setLocale("en");
  const { view } = renderWithApi(<Index />);
  await view;
  await act(async () => {});
  await fireEvent.press(screen.getAllByTestId("location-row")[1]!);
  expect(usePickedWorktree.getState().location).toBeDefined();
  await fireEvent.press(screen.getAllByTestId("session-row")[0]!);
  await act(async () => {});
  expect(usePickedWorktree.getState().location).toBeUndefined();
});

// 2198 M1 (FR-004): the ids the feed listed outlive the page, so a remount still knows a session ended.
it("records the sessions the snapshot listed in the module set", async () => {
  localeStore.getState().setLocale("en");
  const { view, mock } = renderWithApi(<Index />);
  await view;
  await act(async () => {});
  const snap = await mock.api.orchestrator.getSnapshot();
  expect(seenSessions.has(snap.sessions[0]!.id)).toBe(true);
});
