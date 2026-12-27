// 3069 T004: the kit's popover: a labelled dialog beside its anchor, closed by Escape, an outside press
// or a new subject, with the focus back on the anchor.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { Text } from "react-native";
import { AppButton, AppPopover } from "../../src/ui";
import { depth } from "../../src/platform/dialogStack";
import { pressEscape } from "../support/escape";
import { renderWithApi } from "../support/renderWithApi";

const popover = (subject: string) => (
  <AppPopover label="Details" subject={subject} testID="pop" anchor={(a) => <AppButton testID="anchor" label="Open" onPress={a.open} />}>
    <Text>Body</Text>
  </AppPopover>
);

const open = () => act(async () => fireEvent.press(screen.getByTestId("anchor")));

describe("AppPopover", () => {
  it("opens a labelled dialog and closes it by Escape and by an outside press", async () => {
    await renderWithApi(popover("a")).view;
    expect(screen.queryByText("Body")).toBeNull();
    await open();
    expect(screen.getByTestId("pop").props.role).toBe("dialog");
    expect(screen.getByTestId("pop").props.accessibilityLabel).toBe("Details");
    expect(depth()).toBe(1);
    await pressEscape();
    expect(screen.queryByText("Body")).toBeNull();
    await open();
    await act(async () => fireEvent.press(screen.getByLabelText("Close menu", { includeHiddenElements: true })));
    expect(screen.queryByText("Body")).toBeNull();
    expect(depth()).toBe(0);
  });

  it("closes when its subject changes", async () => {
    const { view, rerender } = renderWithApi(popover("a"));
    await view;
    await open();
    await act(async () => void rerender(popover("b")));
    expect(screen.queryByText("Body")).toBeNull();
  });
});
