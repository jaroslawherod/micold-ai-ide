// #1956 T010 (FR-001): the home screen shows the Runs screen for `?runs=<location>`.
import React from "react";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import Index from "../../app/(app)/sessions";
import { localeStore } from "../../src/i18n/localeStore";
import { resetSidebarState } from "../../src/features/platform/sidebar/sidebarState";
import { loadPage } from "../support/mockRouter";
import { renderWithApi } from "../support/renderWithApi";

jest.mock("expo-router", () => require("../support/mockRouter").expoRouter);
beforeEach(() => {
  localeStore.getState().setLocale("en");
  resetSidebarState();
});

it("renders RunsView for ?runs=<location>", async () => {
  loadPage({ runs: "d1-p1-l2" });
  const { view } = renderWithApi(<Index />);
  await view;
  await act(async () => {});
  expect(screen.getByTestId("runs-view")).toBeTruthy();
  expect(screen.queryByTestId("overview-card")).toBeNull();
});

it("falls back to the list for an unknown location", async () => {
  loadPage({ runs: "nowhere" });
  const { view } = renderWithApi(<Index />);
  await view;
  await act(async () => {});
  expect(screen.queryByTestId("runs-view")).toBeNull();
  expect(screen.getAllByTestId("overview-card").length).toBeGreaterThan(0);
});

// #1956 T023 (US3 scenario 2): the card's parallel-count badge opens the Runs screen.
it("opens the Runs screen from a card's count", async () => {
  loadPage({});
  const { view } = renderWithApi(<Index />);
  await view;
  await act(async () => {});
  const card = screen.getAllByTestId("overview-card").find((c) => (c.props.accessibilityLabel as string).startsWith("project-11: feature-2"))!;
  await act(async () => fireEvent.press(within(card).getByTestId("card-runs")));
  expect(screen.getByTestId("runs-view")).toBeTruthy();
  expect(screen.queryByTestId("changes-view")).toBeNull();
});
