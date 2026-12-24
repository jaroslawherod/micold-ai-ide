// 2174 T022 (FR-028, FR-036): a compact chip that opens a menu of choices; picking one calls
// onChange, and the open menu sits in the overlay stack, so Escape closes the menu only.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { AppDialog } from "../../../../src/ui/AppDialog";
import { ChoiceChip } from "../../../../src/features/sessions/transcript/ChoiceChip";
import { isEmpty } from "../../../../src/platform/dialogStack";
import { pressEscape } from "../../../support/escape";
import { renderWithApi } from "../../../support/renderWithApi";

const options = [
  { value: "low", label: "Low" },
  { value: "high", label: "High" },
];

async function show(onChange = jest.fn(), inDialog?: () => void) {
  const chip = <ChoiceChip testID="chip" label="Effort: Low" value="low" options={options} onChange={onChange} />;
  const { view } = renderWithApi(inDialog ? <AppDialog visible onDismiss={inDialog}>{chip}</AppDialog> : chip);
  await view;
  return onChange;
}

/** Presses the chip. */
async function open() {
  await act(async () => fireEvent.press(screen.getByTestId("chip")));
  expect(screen.getByText("High")).toBeTruthy();
}

describe("ChoiceChip", () => {
  it("shows its label as a button and no choices until pressed", async () => {
    await show();
    expect(screen.getByRole("button", { name: "Effort: Low" })).toBeTruthy();
    expect(screen.queryByText("High")).toBeNull();
  });

  it("opens a menu of the options; picking one calls onChange and closes it", async () => {
    const onChange = await show();
    await open();
    expect(screen.getByText("Low")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByText("High")));
    expect(onChange).toHaveBeenCalledWith("high");
    expect(screen.queryByText("High")).toBeNull();
    expect(isEmpty()).toBe(true);
  });

  it("does not call onChange for the current value", async () => {
    const onChange = await show();
    await open();
    await act(async () => fireEvent.press(screen.getByText("Low")));
    expect(onChange).not.toHaveBeenCalled();
  });

  it("registers the open menu in the overlay stack; Escape closes the menu, not the dialog under it", async () => {
    const dismissDialog = jest.fn();
    await show(jest.fn(), dismissDialog);
    await open();
    expect(screen.getByText("High")).toBeTruthy();
    expect(await pressEscape()).toBe(true);
    expect(screen.queryByText("High")).toBeNull();
    expect(dismissDialog).not.toHaveBeenCalled();
    await pressEscape();
    expect(dismissDialog).toHaveBeenCalledTimes(1);
  });
});
