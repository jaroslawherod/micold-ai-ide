// #1953 T001 (FR-005): the shared confirmation names its target, confirms, cancels, and fits 360 px.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ConfirmDialog } from "../../src/components/ConfirmDialog";
import { renderWithApi } from "../support/renderWithApi";

const press = (el: Parameters<typeof fireEvent.press>[0]) => act(async () => fireEvent.press(el));

async function show(props: Partial<React.ComponentProps<typeof ConfirmDialog>> = {}) {
  const onConfirm = jest.fn();
  const onDismiss = jest.fn();
  const { view } = renderWithApi(<ConfirmDialog title="Remove user" body="Remove Ada from this orchestrator?" confirmLabel="Remove" cancelLabel="Cancel" onConfirm={onConfirm} onDismiss={onDismiss} {...props} />);
  await view;
  await act(async () => {});
  return { onConfirm, onDismiss };
}

describe("ConfirmDialog", () => {
  it("shows the title and a body that names the target", async () => {
    await show();
    expect(screen.getByText("Remove user")).toBeTruthy();
    expect(screen.getByTestId("confirm-dialog-body")).toHaveTextContent("Remove Ada from this orchestrator?");
  });

  it("confirms and cancels through their own buttons", async () => {
    const { onConfirm, onDismiss } = await show();
    await press(screen.getByRole("button", { name: "Remove" }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
    await press(screen.getByRole("button", { name: "Cancel" }));
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it("disables both buttons while busy and shows a refusal in words", async () => {
    const { onConfirm } = await show({ busy: true, failure: "The last owner cannot be changed." });
    expect(screen.getByRole("button", { name: "Remove" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeDisabled();
    await press(screen.getByRole("button", { name: "Remove" }));
    expect(onConfirm).not.toHaveBeenCalled();
    expect(screen.getByTestId("confirm-dialog-failure")).toHaveTextContent("The last owner cannot be changed.");
  });

  it("fits a 360 px viewport: it takes the width it has, up to a cap, and wraps its text", async () => {
    await show({ body: "Remove a user with a very long display name that must wrap rather than push the dialog past a phone's width?" });
    // Paper puts the dialog's own style on the surface under the testID's wrapper.
    const styles = JSON.stringify(screen.toJSON());
    expect(styles).toContain('"maxWidth":560');
    expect(styles).toContain('"width":"100%"');
    expect(styles).not.toMatch(/"(min)?[wW]idth":(3[6-9]\d|[4-9]\d\d)[,}]/);
  });
});
