// #2232 FR-005: the Settings page shows the navigation drawer built for the home page, narrow (SettingsDrawer.test.tsx has the wide one; each file mounts one page afresh).
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, cleanup, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import Settings from "../../app/(app)/settings";
import { localeStore } from "../../src/i18n/localeStore";
import { preferences } from "../../src/platform/preferences";
import { loadPage } from "../support/mockRouter";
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

describe("Settings drawer, narrow", () => {
  it("below 600 px the navigation icon opens the modal drawer, and closing it returns to the page", async () => {
    sized(390);
    await settings();
    expect(screen.queryByTestId("sidebar")).toBeNull();
    fireEvent.press(screen.getByTestId("nav-toggle"));
    await act(async () => {});
    expect(screen.getByTestId("modal-drawer")).toBeTruthy();
    expect(screen.getByTestId("sidebar")).toBeTruthy();
    fireEvent.press(screen.getByTestId("modal-drawer-scrim", { includeHiddenElements: true }));
    await act(async () => new Promise((done) => setTimeout(done, 500)));
    expect(screen.queryByTestId("modal-drawer")).toBeNull();
  });
});
