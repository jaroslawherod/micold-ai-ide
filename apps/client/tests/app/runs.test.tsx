// #1956 T010 (FR-001): the home screen shows the Runs screen for `?runs=<location>`.
import React from "react";
import { act, screen } from "@testing-library/react-native";
import Index from "../../app/(app)/index";
import { localeStore } from "../../src/i18n/localeStore";
import { resetSidebarState } from "../../src/features/sidebar/sidebarState";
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
