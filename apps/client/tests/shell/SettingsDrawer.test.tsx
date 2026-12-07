// #2232 FR-005: the Settings page shows the navigation drawer built for the home page, wide and narrow.
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, cleanup, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import Settings from "../../app/(app)/settings";
import { localeStore } from "../../src/i18n/localeStore";
import { preferences } from "../../src/platform/preferences";
import { loadPage, routerCalls } from "../support/mockRouter";
import { renderWithApi } from "../support/renderWithApi";

jest.mock("expo-router", () => require("../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: jest.fn() }));
const dims = require("react-native/Libraries/Utilities/useWindowDimensions").default as jest.Mock;
const sized = (width: number) => dims.mockReturnValue({ width, height: 900, scale: 1, fontScale: 1 });

async function settings() {
  const rendered = renderWithApi(<Settings />, createMockApi());
  await rendered.view;
  await act(async () => {});
}

// Each test mounts the page afresh: one left open (a dialog, a drawer) hides the next one's elements.
afterEach(cleanup);

beforeEach(() => {
  loadPage();
  localeStore.getState().setLocale("en");
  preferences.getState().setDrawerCollapsed(false);
  jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
});

describe("Settings drawer", () => {
  it("shows the sidebar beside the page at desktop width, and a session in it opens home", async () => {
    sized(1280);
    await settings();
    expect(screen.getByTestId("sidebar")).toBeTruthy();
    fireEvent.press(screen.getAllByTestId("session-row")[0]!);
    expect(routerCalls.push).toHaveBeenCalledWith({ pathname: "/", params: { session: expect.any(String) } });
  });

  it("opens New session over Settings and goes to the Overview from the drawer", async () => {
    sized(1280);
    await settings();
    fireEvent.press(screen.getByTestId("new-session-fab", { includeHiddenElements: true }));
    await act(async () => {});
    expect(screen.getByTestId("new-session-dialog")).toBeTruthy();
    fireEvent.press(screen.getByTestId("overview-destination"));
    expect(routerCalls.push).toHaveBeenCalledWith({ pathname: "/", params: {} });
    fireEvent.press(screen.getByTestId("new-session-cancel"));
    await act(async () => {});
  });
});
