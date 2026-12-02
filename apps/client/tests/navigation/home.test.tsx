// The quick switcher on the home screen (#2061 US4 scenario 2): the header button opens it, and the
// picked session opens in the pane.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import Index from "../../app/(app)/index";
import { localeStore } from "../../src/i18n/localeStore";
import { renderWithApi } from "../support/renderWithApi";

it("opens from the header and shows the picked session", async () => {
  localeStore.getState().setLocale("en");
  const { view } = renderWithApi(<Index />);
  await view;
  await act(async () => {});
  expect(screen.getAllByTestId("overview-card").length).toBeGreaterThan(0);
  await fireEvent.press(screen.getByTestId("quick-switcher-open"));
  await fireEvent.changeText(screen.getByTestId("quick-switcher-field"), "main");
  await fireEvent(screen.getByTestId("quick-switcher-field"), "submitEditing");
  await act(async () => {});
  expect(screen.queryByTestId("overview-card")).toBeNull();
});
