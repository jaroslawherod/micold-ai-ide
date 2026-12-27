// #2989 US3 (FR-013): "All sessions" at /sessions is the former main screen whole: the Overview and the
// tree, a session, a worktree's Changes with a file, and its Runs, each with its way back on /sessions.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import Sessions from "../../app/(app)/sessions";
import { localeStore } from "../../src/i18n/localeStore";
import { resetSidebarState } from "../../src/features/platform/sidebar/sidebarState";
import { loadPage, routerCalls } from "../support/mockRouter";
import { renderWithApi } from "../support/renderWithApi";

jest.mock("expo-router", () => require("../support/mockRouter").expoRouter);

const PATH = "/sessions";
async function open(params: Record<string, string> = {}) {
  resetSidebarState();
  loadPage(params, PATH);
  const { view, mock } = renderWithApi(<Sessions />, createMockApi());
  await view;
  await act(async () => {});
  return mock.api.orchestrator.getSnapshot();
}
const press = (id: string) => act(async () => void fireEvent.press(screen.getAllByTestId(id)[0]!));

beforeEach(() => localeStore.getState().setLocale("en"));

it("shows the Overview beside the tree", async () => {
  await open();
  expect(screen.getAllByTestId("overview-card").length).toBeGreaterThan(0);
  expect(screen.getByTestId("sidebar-pane")).toBeTruthy();
});

it("opens a session from the tree on its own address, and goes back to the Overview", async () => {
  await open();
  await press("session-row");
  expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: PATH, params: { session: expect.any(String) } });
  expect(screen.queryByTestId("overview-card")).toBeNull();
  await press("overview-destination");
  expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: PATH, params: {} });
  expect(screen.getAllByTestId("overview-card").length).toBeGreaterThan(0);
});

it("opens Changes from the tree, and goes back to the Overview", async () => {
  await open();
  await press("location-changes");
  expect(routerCalls.push).toHaveBeenLastCalledWith({ pathname: PATH, params: { changes: expect.any(String) } });
  expect(screen.getByTestId("changes-view")).toBeTruthy();
  await press("overview-destination");
  expect(screen.queryByTestId("changes-view")).toBeNull();
});

it("opens a saved address of a session, Changes with a file, and Runs", async () => {
  const snapshot = await open();
  const location = snapshot.locations[0]!.id;
  await screen.unmount();
  await open({ session: snapshot.sessions[0]!.id });
  expect(screen.getByTestId("session-scroll")).toBeTruthy();
  await screen.unmount();
  await open({ changes: location, file: "src/a.ts" });
  expect(screen.getByTestId("changes-scroll")).toBeTruthy();
  await screen.unmount();
  await open({ runs: location });
  expect(screen.getByTestId("runs-scroll")).toBeTruthy();
});
