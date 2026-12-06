// 2174 T049 (FR-036, FR-039, contracts/client-ui.md IconAction): a Paper IconButton in a tooltip, a
// 48 px target, named by its label; the tooltip shows on hover, focus and long press.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { IconAction } from "../../src/components/IconAction";
import { renderWithApi } from "../support/renderWithApi";

async function show(props: Partial<React.ComponentProps<typeof IconAction>> = {}) {
  const onPress = jest.fn();
  const { view } = renderWithApi(<IconAction icon="cog" label="Settings" onPress={onPress} testID="action" {...props} />);
  await view;
  return onPress;
}

describe("IconAction", () => {
  it("is a button named by its label that calls onPress", async () => {
    const onPress = await show();
    const button = screen.getByRole("button", { name: "Settings" });
    await act(async () => fireEvent.press(button));
    expect(onPress).toHaveBeenCalledTimes(1);
  });

  it("has a 48 px target", async () => {
    await show();
    // The pressable fills Paper's button container, which carries the size.
    type Node = { props: { style?: unknown }; parent: Node | null };
    const sizes: unknown[] = [];
    for (let node = screen.getByTestId("action") as unknown as Node | null; node; node = node.parent) {
      const style = StyleSheet.flatten(node.props.style as never) as { width?: number; height?: number } | undefined;
      if (style?.width !== undefined) sizes.push([style.width, style.height]);
    }
    expect(sizes[0]).toEqual([48, 48]);
  });

  it.each([
    ["hover", "hoverIn", "hoverOut"],
    ["focus", "focus", "blur"],
  ])("shows its label in a tooltip on %s, and hides it after", async (_how, on, off) => {
    await show();
    expect(screen.queryByTestId("tooltip")).toBeNull();
    await act(async () => fireEvent(screen.getByTestId("action"), on));
    expect(screen.getByTestId("tooltip")).toHaveTextContent("Settings");
    await act(async () => fireEvent(screen.getByTestId("action"), off));
    expect(screen.queryByTestId("tooltip")).toBeNull();
  });

  it("shows the tooltip on a long press", async () => {
    await show();
    await act(async () => fireEvent(screen.getByTestId("action"), "longPress"));
    expect(screen.getByTestId("tooltip")).toHaveTextContent("Settings");
  });

  it("is disabled and says why in the tooltip", async () => {
    await show({ disabled: true, disabledReason: "No daemon is online" });
    const button = screen.getByTestId("action");
    expect(button).toBeDisabled();
    await act(async () => fireEvent(button, "hoverIn"));
    expect(screen.getByTestId("tooltip")).toHaveTextContent("Settings — No daemon is online");
  });

  it("names its shortcut in the tooltip, not in its accessible name (FR-032)", async () => {
    await show({ label: "Go to", shortcut: "switcher" });
    expect(screen.getByRole("button", { name: "Go to" })).toBeTruthy();
    await act(async () => fireEvent(screen.getByTestId("action"), "hoverIn"));
    expect(screen.getByTestId("tooltip")).toHaveTextContent(/^Go to \((Ctrl|Cmd)\+K\)$/);
  });
});
