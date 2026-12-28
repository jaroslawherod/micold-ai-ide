// #2277 T026 (FR-008, US2 scenarios 1 and 2): the Settings route fills the window with no navigation
// drawer, wide or narrow; its back control returns to the page it was opened from, or home when it
// was opened directly; a tab picked replaces the address's section, and the address is the selection (#3109).
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, cleanup, fireEvent, screen } from "@testing-library/react-native";
import { createMockApi } from "@micold/protocol/mock";
import Settings from "../../../../app/(app)/settings";
import { localeStore } from "../../../../src/i18n/localeStore";
import { loadPage, routerCalls } from "../../../support/mockRouter";
import { renderWithApi } from "../../../support/renderWithApi";

jest.mock("expo-router", () => require("../../../support/mockRouter").expoRouter);
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ __esModule: true, default: jest.fn() }));
const dims = require("react-native/Libraries/Utilities/useWindowDimensions").default as jest.Mock;
const sized = (width: number) => dims.mockReturnValue({ width, height: 900, scale: 1, fontScale: 1 });

async function settings() {
  const rendered = renderWithApi(<Settings />, createMockApi());
  await rendered.view;
  await act(async () => {});
}

afterEach(cleanup);

beforeEach(() => {
  loadPage();
  localeStore.getState().setLocale("en");
  jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
});

describe("Settings route", () => {
  it.each([1280, 390])("shows no sidebar and no navigation toggle at %i px", async (width) => {
    sized(width);
    await settings();
    expect(screen.getByTestId("settings-page")).toBeTruthy();
    expect(screen.queryByTestId("sidebar", { includeHiddenElements: true })).toBeNull();
    expect(screen.queryByTestId("nav-toggle", { includeHiddenElements: true })).toBeNull();
    expect(screen.getByTestId("settings-index")).toBeTruthy();
  });

  it("goes back to the page it was opened from", async () => {
    sized(1280);
    routerCalls.push({ pathname: "/settings", params: {} });
    await settings();
    await act(async () => fireEvent.press(screen.getByTestId("settings-back")));
    expect(routerCalls.back).toHaveBeenCalledTimes(1);
  });

  it("goes home when Settings was opened directly", async () => {
    sized(1280);
    loadPage({}, "/settings");
    await settings();
    await act(async () => fireEvent.press(screen.getByTestId("settings-back")));
    expect(routerCalls.back).not.toHaveBeenCalled();
    expect(routerCalls.replace).toHaveBeenLastCalledWith({ pathname: "/", params: {} });
  });

  it("replaces the address's section when one is picked, so Back still leaves Settings", async () => {
    sized(390);
    await settings();
    await act(async () => fireEvent.press(screen.getByTestId("settings-section-projects")));
    // Not `replace`, which would build the page anew and lose what the opened tabs hold.
    expect(routerCalls.setParams.mock.calls).toEqual([[{ section: "projects" }]]);
    expect(routerCalls.replace).not.toHaveBeenCalled();
    expect(routerCalls.push).not.toHaveBeenCalled();
    expect(screen.getByRole("tab", { selected: true })).toBe(screen.getByTestId("settings-section-projects"));
    expect(screen.getByTestId("settings-panel-projects")).toBeTruthy();
    expect(screen.queryByTestId("settings-panel-account")).toBeNull();
  });
});
