// 2174 T074 (FR-038, contracts/client-ui.md NewSessionFab): New session as an MD3 FAB, extended at the
// top of the drawer, icon-only on the rail, floating at the list level's bottom end corner; disabled
// with a reason while no daemon is online.
import React from "react";
import { StyleSheet } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { FAB_RESERVE, NewSessionFab } from "../../../../src/features/platform/shell/NewSessionFab";
import * as keyboard from "../../../../src/platform/keyboard";
import { renderWithApi } from "../../../support/renderWithApi";
import { shape } from "../../../../src/theme/tokens.generated";

async function show(props: Partial<React.ComponentProps<typeof NewSessionFab>> = {}) {
  const onPress = jest.fn();
  const { view } = renderWithApi(<NewSessionFab variant="extended" label="New session" onPress={onPress} {...props} />);
  await view;
  return onPress;
}

const flat = (testID: string) => StyleSheet.flatten(screen.getByTestId(testID).props.style as never) as Record<string, unknown>;

describe("NewSessionFab", () => {
  it("extended shows its label beside an icon and opens New session", async () => {
    const onPress = await show();
    const fab = screen.getByRole("button", { name: "New session" });
    expect(screen.getByText("New session")).toBeTruthy();
    await act(async () => fireEvent.press(fab));
    expect(onPress).toHaveBeenCalledTimes(1);
  });

  it("icon is icon-only, still named", async () => {
    await show({ variant: "icon" });
    expect(screen.queryByText("New session")).toBeNull();
    expect(screen.getByRole("button", { name: "New session" })).toBeTruthy();
  });

  it("icon is flat with a shape.medium corner, as the rail's tiles (#3127)", async () => {
    await show({ variant: "icon" });
    const layers = [flat("new-session-fab-container-outer-layer"), flat("new-session-fab-container")];
    for (const layer of layers) {
      expect(layer.borderRadius).toBe(shape.medium);
      expect(layer.shadowOpacity ?? 0).toBe(0);
    }
  });

  it("floating sits at the bottom end corner, and the list reserves room for it", async () => {
    await show({ variant: "floating" });
    const style = flat("new-session-fab-slot");
    expect(style.position).toBe("absolute");
    expect(style.bottom).toBeDefined();
    expect(style.end).toBeDefined();
    expect(style.left).toBeUndefined();
    expect(FAB_RESERVE).toBeGreaterThanOrEqual(56);
  });

  it("is disabled with its reason in the tooltip", async () => {
    await show({ disabledReason: "No daemon is online" });
    const fab = screen.getByTestId("new-session-fab");
    expect(fab).toBeDisabled();
    await act(async () => fireEvent(fab, "hoverIn"));
    expect(screen.getByTestId("tooltip")).toHaveTextContent("New session — No daemon is online");
  });

  it.each([
    [false, "New session (Alt+N)"],
    [true, "New session (Option+N)"],
  ])("names Alt+N in its tooltip, Option+N on macOS (mac: %s)", async (mac, tip) => {
    const spy = jest.spyOn(keyboard, "isMac").mockReturnValue(mac);
    await show({ variant: "icon" });
    await act(async () => fireEvent(screen.getByTestId("new-session-fab"), "hoverIn"));
    expect(screen.getByTestId("tooltip")).toHaveTextContent(tip);
    spy.mockRestore();
  });
});
