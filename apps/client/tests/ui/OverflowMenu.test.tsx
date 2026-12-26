// 2174 T049 (FR-036, contracts/client-ui.md OverflowMenu): a "dots-vertical" IconAction opening a
// Paper Menu of items; the open menu sits in the overlay stack, so Escape closes it alone.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { AppDialog } from "../../src/ui/AppDialog";
import { OverflowMenu, type OverflowMenuItem } from "../../src/ui/OverflowMenu";
import { isEmpty } from "../../src/platform/dialogStack";
import { buildTheme } from "../../src/theme/buildTheme";
import { typeScale } from "../../src/theme/tokens.generated";
import { pressEscape } from "../support/escape";
import { renderWithApi } from "../support/renderWithApi";

function items(): OverflowMenuItem[] {
  return [
    { id: "rename", label: "Rename", onPress: jest.fn() },
    { id: "forget", label: "Forget", onPress: jest.fn(), destructive: true },
  ];
}

async function show(list = items(), inDialog?: () => void) {
  const menu = <OverflowMenu label="More actions" items={list} testID="more" />;
  const { view } = renderWithApi(inDialog ? <AppDialog visible onDismiss={inDialog}>{menu}</AppDialog> : menu);
  await view;
  return list;
}

async function open() {
  await act(async () => fireEvent.press(screen.getByRole("button", { name: "More actions" })));
  expect(screen.getByText("Rename")).toBeTruthy();
}

describe("OverflowMenu", () => {
  it("shows a button named by its label and no items until pressed", async () => {
    await show();
    expect(screen.getByRole("button", { name: "More actions" })).toBeTruthy();
    expect(screen.queryByText("Rename")).toBeNull();
  });

  it("runs a picked item and closes", async () => {
    const list = await show();
    await open();
    await act(async () => fireEvent.press(screen.getByTestId("rename")));
    expect(list[0]!.onPress).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("Rename")).toBeNull();
    expect(isEmpty()).toBe(true);
  });

  it("registers in the overlay stack while open; Escape closes it", async () => {
    await show();
    expect(isEmpty()).toBe(true);
    await open();
    expect(isEmpty()).toBe(false);
    expect(await pressEscape()).toBe(true);
    expect(screen.queryByText("Rename")).toBeNull();
    expect(isEmpty()).toBe(true);
  });

  it("closes alone when it is open over a dialog", async () => {
    const dismissDialog = jest.fn();
    await show(items(), dismissDialog);
    await open();
    await pressEscape();
    expect(screen.queryByText("Rename")).toBeNull();
    expect(dismissDialog).not.toHaveBeenCalled();
    await pressEscape();
    expect(dismissDialog).toHaveBeenCalledTimes(1);
  });

  it("marks a destructive item in the error colour", async () => {
    await show();
    await open();
    const error = buildTheme("light").colors.error;
    expect(screen.getByText("Forget")).toHaveStyle({ color: error });
    expect(screen.getByText("Rename")).not.toHaveStyle({ color: error });
  });

  // 2381 T068 (R-MENU-1): bodyMedium items.
  it("draws its items in bodyMedium", async () => {
    await show();
    await open();
    expect(screen.getByText("Rename")).toHaveStyle({ fontSize: typeScale.bodyMedium.size, lineHeight: typeScale.bodyMedium.lineHeight });
  });
});
