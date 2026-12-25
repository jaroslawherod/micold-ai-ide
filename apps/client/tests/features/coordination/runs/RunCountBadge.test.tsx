// #1956 T016 (US3 scenarios 1, 3; FR-007; contracts/ui-contract.md *Badge*): the parallel-count badge
// shows from two running sessions, is a named button whose text is the number, and reports a press.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { RunCountBadge } from "../../../../src/features/coordination/runs/RunCountBadge";
import { localeStore } from "../../../../src/i18n/localeStore";
import { renderWithApi } from "../../../support/renderWithApi";

async function badge(count: number, onPress = jest.fn()) {
  const { view } = renderWithApi(<RunCountBadge count={count} onPress={onPress} testID="badge" />);
  await view;
  return onPress;
}

describe("RunCountBadge", () => {
  beforeEach(() => localeStore.getState().setLocale("en"));

  it.each([0, 1])("renders nothing at %i", async (count) => {
    await badge(count);
    expect(screen.queryByTestId("badge")).toBeNull();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("is a button named for the count, showing the number, from 2", async () => {
    await badge(3);
    const button = screen.getByRole("button", { name: "Open runs, 3 running in parallel" });
    expect(button.props.testID).toBe("badge");
    expect(screen.getByText("3")).toBeTruthy();
  });

  it("calls onPress when pressed", async () => {
    const onPress = await badge(2);
    await act(async () => fireEvent.press(screen.getByTestId("badge")));
    expect(onPress).toHaveBeenCalledTimes(1);
  });

  it("speaks Polish", async () => {
    localeStore.getState().setLocale("pl");
    await badge(4);
    expect(screen.getByRole("button", { name: "Otwórz uruchomienia, równolegle działa: 4" })).toBeTruthy();
  });
});
