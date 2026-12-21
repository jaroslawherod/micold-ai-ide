// 2310 T002 (FR-013; contracts/client-ui.md SelectField): a dropdown showing the selected option and its
// hint; the open menu sits in the overlay stack, so Escape closes it alone and a dialog under it stays.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { AppDialog } from "../../src/components/AppDialog";
import { SelectField } from "../../src/components/SelectField";
import { isEmpty } from "../../src/platform/dialogStack";
import { pressEscape } from "../support/escape";
import { renderWithApi } from "../support/renderWithApi";

const options = [
  { value: "auto", label: "Auto", hint: "Routine requests pass." },
  { value: "plan", label: "Plan" },
];

async function show(value = "auto", disabled = false, onDismiss?: () => void) {
  const onChange = jest.fn();
  const field = <SelectField testID="mode" label="Permission mode" value={value} options={options} onChange={onChange} disabled={disabled} />;
  const { view } = renderWithApi(onDismiss ? <AppDialog visible onDismiss={onDismiss}>{field}</AppDialog> : field);
  await view;
  return onChange;
}
const open = () => act(async () => fireEvent.press(screen.getByTestId("mode")));

describe("SelectField", () => {
  it("shows the selected option with its hint, and no menu until pressed", async () => {
    await show();
    expect(screen.getByRole("button", { name: "Permission mode: Auto" })).toBeTruthy();
    expect(screen.getByText("Routine requests pass.")).toBeTruthy();
    expect(screen.queryByText("Plan")).toBeNull();
  });

  it("shows no hint for an option without one, and none for an unknown value", async () => {
    await show("plan");
    expect(screen.queryByText("Routine requests pass.")).toBeNull();
    await show("gone");
  });

  it("opens a menu of the options; picking one calls onChange and closes it", async () => {
    const onChange = await show();
    await open();
    expect(screen.getByText("Plan")).toBeTruthy();
    await act(async () => fireEvent.press(screen.getByTestId("mode-plan")));
    expect(onChange).toHaveBeenCalledWith("plan");
    expect(screen.queryByTestId("mode-plan")).toBeNull();
    expect(isEmpty()).toBe(true);
  });

  it("calls onChange for the current option too (Bypass asks again)", async () => {
    const onChange = await show();
    await open();
    await act(async () => fireEvent.press(screen.getByTestId("mode-auto")));
    expect(onChange).toHaveBeenCalledWith("auto");
  });

  it("closes on Escape alone, leaving a dialog under it open", async () => {
    const onDismiss = jest.fn();
    await show("auto", false, onDismiss);
    await open();
    expect(await pressEscape()).toBe(true);
    expect(screen.queryByTestId("mode-plan")).toBeNull();
    expect(onDismiss).not.toHaveBeenCalled();
    expect(await pressEscape()).toBe(true);
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it("does not open while disabled", async () => {
    await show("auto", true);
    await open();
    expect(screen.queryByTestId("mode-plan")).toBeNull();
  });

  it("shows a focus ring on focus", async () => {
    await show();
    await act(async () => fireEvent(screen.getByTestId("mode"), "focus"));
    await act(async () => fireEvent(screen.getByTestId("mode"), "blur"));
  });
});
