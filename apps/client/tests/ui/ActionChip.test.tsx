// #3030: the kit's chip (R-CHIP-1): a short visible text beside the full accessible name, which its tooltip
// shows, and a 40 px target.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ActionChip } from "../../src/ui";
import { renderWithApi } from "../support/renderWithApi";

async function show(props: Partial<React.ComponentProps<typeof ActionChip>> = {}) {
  const onPress = jest.fn();
  await renderWithApi(<ActionChip label="Attach pictures" text="Attach" onPress={onPress} testID="chip" {...props} />).view;
  return onPress;
}

describe("ActionChip", () => {
  it("shows its short text and is named by the whole label", async () => {
    const onPress = await show();
    const chip = screen.getByRole("button", { name: "Attach pictures" });
    expect(chip).toHaveTextContent("Attach");
    await act(async () => fireEvent.press(chip));
    expect(onPress).toHaveBeenCalledTimes(1);
  });

  it("shows the label itself when there is no short text, on one line", async () => {
    await show({ text: undefined, label: "Model: Default" });
    expect(screen.getByText("Model: Default").props.numberOfLines).toBe(1);
  });

  it("says the whole label in a tooltip", async () => {
    await show();
    await act(async () => fireEvent(screen.getByTestId("chip"), "hoverIn"));
    expect(screen.getByTestId("tooltip")).toHaveTextContent("Attach pictures");
  });

  it("has a target 40 px high", async () => {
    await show();
    expect(StyleSheet.flatten(screen.getByTestId("chip").props.style).minHeight).toBe(40);
  });

  it("is off when disabled, and says whether it is expanded", async () => {
    const onPress = await show({ disabled: true, expanded: true });
    const chip = screen.getByTestId("chip");
    expect(chip).toBeDisabled();
    expect(chip).toBeExpanded();
    await act(async () => fireEvent.press(chip));
    expect(onPress).not.toHaveBeenCalled();
  });
});
