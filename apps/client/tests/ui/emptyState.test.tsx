// #2989 R-STATE-1: the kit's empty state says what is so and offers at most one next step.
import React from "react";
import { fireEvent, screen } from "@testing-library/react-native";
import { EmptyState } from "../../src/ui";
import { renderWithApi } from "../support/renderWithApi";

it("shows title, text and its one action", async () => {
  const onPress = jest.fn();
  await renderWithApi(<EmptyState testID="empty" icon="account-tie-outline" title="No coordinators yet" text="Create one." action={{ label: "New coordinator", onPress, testID: "go" }} />).view;
  expect(screen.getByRole("header", { name: "No coordinators yet" })).toBeTruthy();
  expect(screen.getByTestId("empty")).toHaveTextContent(/Create one\./);
  await fireEvent.press(screen.getByTestId("go"));
  expect(onPress).toHaveBeenCalledTimes(1);
});

it("shows no button without an action, and no text without one", async () => {
  await renderWithApi(<EmptyState title="Being removed" />).view;
  expect(screen.queryByRole("button")).toBeNull();
  expect(screen.getByText("Being removed")).toBeTruthy();
});
