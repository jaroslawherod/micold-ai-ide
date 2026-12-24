// 2174 T075 (FR-021, FR-025, contracts/client-ui.md NavigationDrawer): the MD3 standard drawer, its
// width given, on the surface-container-low tone with a divider at its end edge; the header stays put
// while the body scrolls.
import React from "react";
import { StyleSheet } from "react-native";
import { Text } from "react-native-paper";
import { screen, within } from "@testing-library/react-native";
import { NavigationDrawer } from "../../../../src/features/platform/shell/NavigationDrawer";
import { buildTheme } from "../../../../src/theme/buildTheme";
import { renderWithApi } from "../../../support/renderWithApi";

async function show() {
  const { view } = renderWithApi(
    <NavigationDrawer width={300} header={<Text>head</Text>} footer={<Text>foot</Text>} label="Navigation">
      <Text>body</Text>
    </NavigationDrawer>,
  );
  await view;
}

describe("NavigationDrawer", () => {
  it("is as wide as asked, on surface-container-low, with a divider at its end edge", async () => {
    await show();
    const style = StyleSheet.flatten(screen.getByTestId("drawer").props.style as never) as Record<string, unknown>;
    expect(style.width).toBe(300);
    expect(style.backgroundColor).toBe(buildTheme("light").extraColors.surfaceContainerLow);
    expect(style.borderEndWidth).toBe(StyleSheet.hairlineWidth);
    expect(style.borderLeftWidth ?? style.borderRightWidth).toBeUndefined();
  });

  it("keeps the header outside the scrolling body, the footer below it", async () => {
    await show();
    const drawer = screen.getByTestId("drawer");
    expect(within(drawer).getByText("head")).toBeTruthy();
    const body = screen.getByTestId("drawer-body");
    expect(within(body as never).getByText("body")).toBeTruthy();
    expect(within(body as never).queryByText("head")).toBeNull();
    expect(within(body as never).queryByText("foot")).toBeNull();
    expect(within(drawer).getByText("foot")).toBeTruthy();
  });
});
