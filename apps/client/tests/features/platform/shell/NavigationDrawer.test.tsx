// 2174 T075 (FR-021, FR-025, contracts/client-ui.md NavigationDrawer): the MD3 standard drawer, its
// width given, on the surface-container-low tone with a divider at its end edge; the header stays put
// while the body scrolls.
import React from "react";
import { StyleSheet } from "react-native";
import { Text } from "react-native-paper";
import { act, fireEvent, screen, within } from "@testing-library/react-native";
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

  // #2989 research R11: the desk caps what is shown so that its pane keeps its width; the person's own width stays.
  describe("with a maxWidth below the remembered width", () => {
    async function capped(maxWidth = 260) {
      const onResize = jest.fn();
      await renderWithApi(
        <NavigationDrawer width={480} maxWidth={maxWidth} onResize={onResize} header={null} label="Navigation">
          <Text>body</Text>
        </NavigationDrawer>,
      ).view;
      const key = (k: string) => act(async () => void fireEvent(screen.getByTestId("drawer-resize"), "keyDown", { key: k }));
      const shown = () => (StyleSheet.flatten(screen.getByTestId("drawer").props.style as never) as { width: number }).width;
      return { onResize, key, shown };
    }

    it("is as wide as the cap and says so on the handle, without changing the remembered width", async () => {
      const { onResize, shown } = await capped();
      expect(shown()).toBe(260);
      expect(screen.getByTestId("drawer-resize").props["aria-valuemax"]).toBe(260);
      expect(screen.getByTestId("drawer-resize").props["aria-valuenow"]).toBe(260);
      expect(onResize).not.toHaveBeenCalled();
    });

    it("does not take the cap for a choice: a key that changes nothing keeps the remembered width", async () => {
      const { onResize, key } = await capped();
      await key("ArrowRight");
      await key("End");
      expect(onResize).not.toHaveBeenCalled();
      await key("ArrowLeft");
      expect(onResize).toHaveBeenCalledWith(244);
    });

    it("stops a drag at the cap", async () => {
      const { onResize, shown } = await capped();
      const handle = () => screen.getByTestId("drawer-resize");
      const at = (clientX: number) => ({ button: 0, pointerId: 1, clientX, currentTarget: {}, preventDefault() {} });
      await act(async () => void fireEvent(handle(), "pointerDown", at(260)));
      await act(async () => void fireEvent(handle(), "pointerMove", at(250)));
      expect(shown()).toBe(250);
      await act(async () => void fireEvent(handle(), "pointerMove", at(400)));
      expect(shown()).toBe(260);
      await act(async () => void fireEvent(handle(), "pointerUp", at(400)));
      expect(onResize).not.toHaveBeenCalled();
    });

    it("is never narrower than the drawer's least width", async () => {
      expect((await capped(100)).shown()).toBe(240);
    });
  });
});
