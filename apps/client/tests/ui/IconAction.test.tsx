// 2174 T049 (FR-036, FR-039, contracts/client-ui.md IconAction): a Paper IconButton in a tooltip, a
// 48 px target, named by its label; the tooltip shows on hover, focus and long press.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { isEmpty } from "../../src/platform/dialogStack";
import { buildTheme } from "../../src/theme/buildTheme";
import { IconAction } from "../../src/ui/IconAction";
import { tipPlace } from "../../src/ui/Tooltip";
import { pressEscape } from "../support/escape";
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

  it("shows in the error colour with the danger tone (#3030)", async () => {
    await show({ tone: "danger" });
    const error = buildTheme("light").colors.error;
    const colours: unknown[] = [];
    type Node = { props?: { style?: unknown; color?: unknown }; children?: (Node | string)[] };
    const walk = (n: Node | string) => {
      if (typeof n === "string") return;
      colours.push(n.props?.color, (StyleSheet.flatten(n.props?.style as never) as { color?: string } | undefined)?.color);
      n.children?.forEach(walk);
    };
    walk(screen.getByTestId("action") as unknown as Node);
    expect(colours).toContain(error);
  });

  describe("with its tip on press (#3030)", () => {
    const press = () => act(async () => fireEvent.press(screen.getByTestId("action")));
    const leave = () => act(async () => fireEvent(screen.getByTestId("action"), "hoverOut"));

    it("keeps the tip after the pointer left, until a second press", async () => {
      await show({ tipOnPress: true });
      await act(async () => fireEvent(screen.getByTestId("action"), "hoverIn"));
      await press();
      await leave();
      expect(screen.getByTestId("tooltip")).toHaveTextContent("Settings");
      expect(isEmpty()).toBe(false);
      await press();
      await leave();
      expect(screen.queryByTestId("tooltip")).toBeNull();
      expect(isEmpty()).toBe(true);
    });

    it("lets it go with the focus, so that the shortcuts are not held back", async () => {
      await show({ tipOnPress: true });
      await act(async () => fireEvent(screen.getByTestId("action"), "focus"));
      await press();
      await leave();
      expect(isEmpty()).toBe(false);
      await act(async () => fireEvent(screen.getByTestId("action"), "blur"));
      expect(screen.queryByTestId("tooltip")).toBeNull();
      expect(isEmpty()).toBe(true);
    });

    it("lets it go on Escape", async () => {
      await show({ tipOnPress: true });
      await press();
      expect(await pressEscape()).toBe(true);
      expect(screen.queryByTestId("tooltip")).toBeNull();
    });

    it("does not take a press without it", async () => {
      await show();
      await press();
      expect(screen.queryByTestId("tooltip")).toBeNull();
    });
  });

  it("places a tip under its button, or, by its own height, above it when there is no room below (#3030)", () => {
    const win = { width: 400, height: 800 };
    const tip = { width: 100, height: 60 };
    expect(tipPlace({ x: 150, y: 100, width: 48, height: 48 }, tip, win)).toEqual({ top: 153, start: 124 });
    expect(tipPlace({ x: 0, y: 740, width: 48, height: 48 }, tip, win)).toEqual({ top: 675, start: 10 });
    expect(tipPlace({ x: 380, y: 100, width: 20, height: 48 }, tip, win).start).toBe(290);
    // Too high for both: its first lines are in the window.
    expect(tipPlace({ x: 0, y: 700, width: 48, height: 48 }, { width: 100, height: 760 }, win).top).toBe(10);
  });
});
