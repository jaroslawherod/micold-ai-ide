// #2381 M5.4 (R-CHIP-1): the kit's one chip, for a choice, an action and a removable item.
import React, { type ReactElement } from "react";
import { StyleSheet, type View } from "react-native";
import { PaperProvider } from "react-native-paper";
import { act, fireEvent, render, screen } from "@testing-library/react-native";
import { buildTheme, type Scheme } from "../../src/theme/buildTheme";
import { colors, shape, typeScale } from "../../src/theme/tokens.generated";
import { AppChip } from "../../src/ui";

let mockWindowWidth = 1280;
jest.mock("react-native/Libraries/Utilities/useWindowDimensions", () => ({ default: () => ({ width: mockWindowWidth, height: 800, scale: 1, fontScale: 1 }) }));

const flat = (el: { props: { style?: unknown } }) => StyleSheet.flatten(el.props.style as object) as Record<string, unknown>;

async function show(ui: ReactElement, scheme: Scheme) {
  await act(async () => {
    render(<PaperProvider theme={buildTheme(scheme)}>{ui}</PaperProvider>);
  });
}

describe.each(["light", "dark"] as const)("AppChip (%s)", (scheme) => {
  const c = colors[scheme];
  beforeEach(() => (mockWindowWidth = 1280));

  it("is a surfaceContainer button with shape.small and one labelMedium line", async () => {
    const onPress = jest.fn();
    await show(<AppChip label="Attach" accessibilityLabel="Attach pictures" onPress={onPress} testID="c" />, scheme);
    expect(flat(screen.getByTestId("c"))).toMatchObject({ backgroundColor: c.surfaceContainer, borderRadius: shape.small, minHeight: 30 });
    const text = screen.getByText("Attach");
    expect(flat(text)).toMatchObject({ color: c.onSurface, fontSize: typeScale.labelMedium.size });
    expect(text.props.numberOfLines).toBe(1);
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Attach pictures" })));
    expect(onPress).toHaveBeenCalledTimes(1);
  });

  it("is a 40 px target on a phone (R-DENS-1)", async () => {
    mockWindowWidth = 390;
    await show(<AppChip label="Attach" onPress={jest.fn()} testID="c" />, scheme);
    expect(flat(screen.getByTestId("c")).minHeight).toBe(40);
  });

  it("fills with primaryContainer while what it opens is shown, and says so", async () => {
    await show(<><AppChip label="On" expanded onPress={jest.fn()} testID="on" /><AppChip label="Off" expanded={false} onPress={jest.fn()} testID="off" /></>, scheme);
    expect(flat(screen.getByTestId("on")).backgroundColor).toBe(c.primaryContainer);
    expect(flat(screen.getByText("On")).color).toBe(c.onPrimaryContainer);
    expect(screen.getByTestId("on")).toBeExpanded();
    expect(screen.getByTestId("off")).toBeCollapsed();
  });

  it("does not press while disabled", async () => {
    const onPress = jest.fn();
    await show(<AppChip label="Off" disabled onPress={onPress} testID="c" />, scheme);
    await act(async () => fireEvent.press(screen.getByTestId("c")));
    expect(onPress).not.toHaveBeenCalled();
    expect(screen.getByTestId("c")).toBeDisabled();
  });

  it("shows a focus ring and hands out its node", async () => {
    const ref = React.createRef<React.ComponentRef<typeof View>>();
    await show(<AppChip ref={ref} label="Go" onPress={jest.fn()} testID="c" />, scheme);
    expect(ref.current).not.toBeNull();
    await act(async () => fireEvent(screen.getByTestId("c"), "focus"));
    expect(flat(screen.getByTestId("c"))).toMatchObject({ outlineWidth: 2, outlineColor: c.primary });
    await act(async () => fireEvent(screen.getByTestId("c"), "blur"));
    expect(flat(screen.getByTestId("c")).outlineWidth).toBeUndefined();
  });

  it("with onClose is an item with a named close button, not a button itself", async () => {
    const onClose = jest.fn();
    await show(<AppChip label="a.png" onClose={onClose} closeLabel="Remove a.png" testID="c" />, scheme);
    expect(screen.getByTestId("c")).toHaveTextContent(/a\.png/);
    expect(screen.getAllByRole("button")).toHaveLength(1);
    await act(async () => fireEvent.press(screen.getByRole("button", { name: "Remove a.png" })));
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
