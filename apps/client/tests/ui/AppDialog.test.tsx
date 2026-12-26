// 2174 T002 (FR-009, contracts/client-ui.md AppDialog): Escape calls onDismiss while the dialog is
// open, topmost and not busy; it registers in the overlay stack only while visible.
import React from "react";
import { Text } from "react-native-paper";
import { act, screen } from "@testing-library/react-native";
import { AppDialog, AppDialogScroll } from "../../src/ui/AppDialog";
import { isEmpty, push } from "../../src/platform/dialogStack";
import { pressEscape } from "../support/escape";
import { renderWithApi } from "../support/renderWithApi";

async function show(props: { visible?: boolean; busy?: boolean } = {}) {
  const onDismiss = jest.fn();
  const ui = (p: { visible?: boolean; busy?: boolean }) => (
    <AppDialog visible={p.visible ?? true} busy={p.busy} onDismiss={onDismiss} title="Title" testID="app-dialog" actions={<Text>actions</Text>}>
      <Text>body</Text>
    </AppDialog>
  );
  const { view, rerender } = renderWithApi(ui(props));
  await view;
  return { onDismiss, update: (p: { visible?: boolean; busy?: boolean }) => act(async () => rerender(ui(p))) };
}

describe("AppDialog", () => {
  it("shows its title, body and actions, and closes on Escape", async () => {
    const { onDismiss } = await show();
    expect(screen.getByTestId("app-dialog")).toBeTruthy();
    expect(screen.getByText("Title")).toBeTruthy();
    expect(screen.getByText("body")).toBeTruthy();
    expect(screen.getByText("actions")).toBeTruthy();
    expect(await pressEscape()).toBe(true);
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it("stays open on Escape while busy, and closes once it is not", async () => {
    const { onDismiss, update } = await show({ busy: true });
    await pressEscape();
    expect(onDismiss).not.toHaveBeenCalled();
    await update({ busy: false });
    await pressEscape();
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });

  it("leaves Escape to an overlay above it", async () => {
    const { onDismiss } = await show();
    const above = { onDismiss: jest.fn(), busy: false };
    const remove = push(above);
    await pressEscape();
    remove();
    expect(above.onDismiss).toHaveBeenCalledTimes(1);
    expect(onDismiss).not.toHaveBeenCalled();
  });

  it("registers only while visible", async () => {
    const { onDismiss, update } = await show({ visible: false });
    expect(isEmpty()).toBe(true);
    await update({ visible: true });
    expect(isEmpty()).toBe(false);
    await update({ visible: false });
    expect(isEmpty()).toBe(true);
    await pressEscape();
    expect(onDismiss).not.toHaveBeenCalled();
    await screen.unmount();
  });

  // 2381 T068 (R-DIALOG-1): the title is the kit's `title` text, a heading for assistive technology.
  it("draws its title as a heading in titleLarge", async () => {
    await show();
    expect(screen.getByRole("header", { name: "Title" })).toHaveStyle({ fontSize: 20, lineHeight: 28 });
  });

  it("is narrower when small", async () => {
    const { view } = renderWithApi(
      <AppDialog visible size="small" onDismiss={jest.fn()} testID="small">
        <Text>body</Text>
      </AppDialog>,
    );
    await view;
    expect(screen.getByTestId("small-surface")).toHaveStyle({ maxWidth: 400 });
  });

  it("has a scroll area that is a tab stop only when asked", async () => {
    const { view } = renderWithApi(
      <>
        <AppDialogScroll testID="plain">{null}</AppDialogScroll>
        <AppDialogScroll testID="stop" tabStop maxHeight={200}>
          {null}
        </AppDialogScroll>
      </>,
    );
    await view;
    expect(screen.getByTestId("plain").props.tabIndex).toBeUndefined();
    expect(screen.getByTestId("stop").props.tabIndex).toBe(0);
    expect(screen.getByTestId("stop")).toHaveStyle({ maxHeight: 200 });
  });
});
