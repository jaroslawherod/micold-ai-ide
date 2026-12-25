// 2174 T076 (FR-005, FR-043, contracts/client-ui.md ModalDrawer): the phone's MD3 modal navigation
// drawer over a scrim, at the start edge; it registers in the overlay stack, so Escape closes it, as
// does a press on the scrim; closing gives the keyboard back to `returnFocusTo`.
import React, { createRef } from "react";
import { StyleSheet } from "react-native";
import { Text } from "react-native-paper";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
import { ModalDrawer } from "../../../../src/features/platform/shell/ModalDrawer";
import { isEmpty } from "../../../../src/platform/dialogStack";
import { pressEscape } from "../../../support/escape";
import { renderWithApi } from "../../../support/renderWithApi";

async function show(open = true) {
  const onClose = jest.fn();
  const focus = jest.fn();
  const returnFocusTo = createRef<{ focus(): void }>() as React.MutableRefObject<{ focus(): void } | null>;
  returnFocusTo.current = { focus };
  const ui = (o: boolean) => (
    <ModalDrawer open={o} onClose={onClose} returnFocusTo={returnFocusTo} label="Navigation">
      <Text>inside</Text>
    </ModalDrawer>
  );
  const { view, rerender } = renderWithApi(ui(open));
  await view;
  return { onClose, focus, set: (o: boolean) => act(async () => rerender(ui(o))) };
}

describe("ModalDrawer", () => {
  it("shows nothing while closed and registers no overlay", async () => {
    await show(false);
    expect(screen.queryByTestId("modal-drawer")).toBeNull();
    expect(isEmpty()).toBe(true);
  });

  it("opens at the start edge over a scrim, as a modal dialog", async () => {
    await show();
    const drawer = screen.getByTestId("modal-drawer");
    const style = StyleSheet.flatten(drawer.props.style as never) as Record<string, unknown>;
    expect(style.start).toBe(0);
    expect(style.left).toBeUndefined();
    expect(drawer).toHaveProp("aria-modal", true);
    expect(screen.getByText("inside")).toBeTruthy();
    expect(screen.getByTestId("modal-drawer-scrim", { includeHiddenElements: true })).toBeTruthy();
    expect(isEmpty()).toBe(false);
  });

  it("closes on Escape", async () => {
    const { onClose } = await show();
    expect(await pressEscape()).toBe(true);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("closes on a press on the scrim", async () => {
    const { onClose } = await show();
    await act(async () => fireEvent.press(screen.getByTestId("modal-drawer-scrim", { includeHiddenElements: true })));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("returns the keyboard to returnFocusTo when it closes, and leaves the stack", async () => {
    const { focus, set } = await show();
    await set(false);
    expect(focus).toHaveBeenCalledTimes(1);
    expect(isEmpty()).toBe(true);
  });

  it("pins its footer under the scrolling body (#2989 FR-012)", async () => {
    const returnFocusTo = createRef<unknown>();
    await renderWithApi(
      <ModalDrawer open onClose={() => {}} returnFocusTo={returnFocusTo} label="Navigation" footer={<Text>foot</Text>}>
        <Text>inside</Text>
      </ModalDrawer>,
    ).view;
    expect(within(screen.getByTestId("modal-drawer")).getByText("foot")).toBeTruthy();
    expect(within(screen.getByTestId("modal-drawer-body")).queryByText("foot")).toBeNull();
    expect(within(screen.getByTestId("modal-drawer-body")).getByText("inside")).toBeTruthy();
  });
});
