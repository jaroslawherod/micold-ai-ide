// 2174 T060 (US5 scenarios 1-2, FR-007, FR-014): the top app bar of the home screen holds, in order,
// the navigation icon, the app name, Go to, Settings and the account menu, whose Sign out signs out
// and lands on sign-in; the navigation icon hides and shows the sidebar and remembers it.
import React from "react";
import { AccessibilityInfo } from "react-native";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import Index from "../../app/(app)/index";
import { localeStore } from "../../src/i18n/localeStore";
import { preferences } from "../../src/platform/preferences";
import { loadPage, routerCalls } from "../support/mockRouter";
import { renderWithApi } from "../support/renderWithApi";

jest.mock("expo-router", () => require("../support/mockRouter").expoRouter);

beforeEach(() => {
  loadPage();
  localeStore.getState().setLocale("en");
  preferences.getState().setDrawerCollapsed(false);
  // A pulsing indicator never settles `act`; reduced motion keeps the test to one frame.
  jest.spyOn(AccessibilityInfo, "isReduceMotionEnabled").mockResolvedValue(true);
});

async function home() {
  const rendered = renderWithApi(<Index />);
  await rendered.view;
  await act(async () => {});
  return rendered.mock;
}

describe("app shell", () => {
  it("holds the navigation icon, the app name, Go to, Settings and the account menu, in that order", async () => {
    await home();
    const bar = within(screen.getByTestId("top-app-bar"));
    expect(bar.getAllByRole("button").map((b) => b.props.testID)).toEqual(["nav-toggle", "quick-switcher-open", "settings-open", "account-menu"]);
    expect(bar.getByRole("header", { name: "Micold" })).toBeTruthy();
    expect(bar.getByTestId("quick-switcher-open")).toHaveTextContent(/^Go to… Ctrl\+K$/);
    expect(bar.getByRole("button", { name: "Settings" })).toBeTruthy();
    expect(bar.getByRole("button", { name: "Account" })).toBeTruthy();
  });

  it("shows no language picker", async () => {
    await home();
    expect(screen.queryByRole("radiogroup")).toBeNull();
  });

  it("opens the quick switcher from Go to", async () => {
    await home();
    await act(async () => fireEvent.press(screen.getByTestId("quick-switcher-open")));
    expect(screen.getByTestId("quick-switcher-field")).toBeTruthy();
  });

  it("opens the Settings page from the Settings icon", async () => {
    await home();
    await act(async () => fireEvent.press(screen.getByTestId("settings-open")));
    expect(routerCalls.push).toHaveBeenCalledWith("/settings");
  });

  it("signs out from the account menu and lands on sign-in", async () => {
    const mock = await home();
    const signOut = jest.spyOn(mock.api.auth, "signOut");
    await act(async () => fireEvent.press(screen.getByTestId("account-menu")));
    await act(async () => fireEvent.press(screen.getByTestId("sign-out")));
    expect(signOut).toHaveBeenCalledTimes(1);
    expect(routerCalls.replace).toHaveBeenCalledWith("/sign-in");
  });

  it("hides and shows the sidebar from the navigation icon, and remembers it", async () => {
    await home();
    const toggle = () => act(async () => fireEvent.press(screen.getByTestId("nav-toggle")));
    expect(screen.getByTestId("sidebar-pane")).toBeTruthy();
    expect(screen.getByTestId("nav-toggle")).toBeExpanded();
    await toggle();
    expect(screen.queryByTestId("sidebar-pane")).toBeNull();
    expect(screen.getByTestId("nav-toggle")).not.toBeExpanded();
    expect(preferences.getState().drawerCollapsed).toBe(true);
    await toggle();
    expect(screen.getByTestId("sidebar-pane")).toBeTruthy();
    expect(preferences.getState().drawerCollapsed).toBe(false);
  });

  it("starts with the sidebar hidden when it was left hidden", async () => {
    preferences.getState().setDrawerCollapsed(true);
    await home();
    expect(screen.queryByTestId("sidebar-pane")).toBeNull();
  });

  it("is in Polish", async () => {
    localeStore.getState().setLocale("pl");
    await home();
    const bar = within(screen.getByTestId("top-app-bar"));
    expect(bar.getByRole("button", { name: "Ustawienia" })).toBeTruthy();
    expect(bar.getByRole("button", { name: "Konto" })).toBeTruthy();
  });
});
