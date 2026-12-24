// 2232 T025 (FR-008): the components that mirror for a right-to-left page read `isRtl()` at render,
// since react-native-web leaves `I18nManager.isRTL` false.
import React from "react";
import { Animated, StyleSheet } from "react-native";
import { Text } from "react-native-paper";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { IconAction } from "../../src/ui/IconAction";
import { ModalDrawer } from "../../src/features/platform/shell/ModalDrawer";
import { NavigationRail } from "../../src/features/platform/shell/NavigationRail";
import { ResizeHandle } from "../../src/features/platform/shell/ResizeHandle";
import { isRtl } from "../../src/platform/direction";
import { renderWithApi } from "../support/renderWithApi";

jest.mock("../../src/platform/direction", () => {
  const isRtl = jest.fn(() => false);
  return { isRtl, useIsRtl: () => isRtl() };
});
const setRtl = (v: boolean) => (isRtl as jest.Mock).mockReturnValue(v);
afterEach(() => setRtl(false));

const flat = (n: { props: { style?: unknown } }) => StyleSheet.flatten(n.props.style as never) as Record<string, unknown> | undefined;
type Json = { props?: Record<string, unknown>; children?: Array<Json | string> | null };
const all = (n: Json | Json[] | string | null): Json[] => (!n || typeof n === "string" ? [] : Array.isArray(n) ? n.flatMap(all) : [n, ...(n.children ?? []).flatMap(all)]);
const hasMirror = () => all(screen.toJSON() as Json).some((n) => ((flat({ props: n.props ?? {} })?.transform as Array<{ scaleX?: number }> | undefined) ?? []).some((x) => x.scaleX === -1));

describe("direction-aware components", () => {
  it("ResizeHandle steps the other way under RTL by default", async () => {
    setRtl(true);
    const onCommit = jest.fn();
    const { view } = renderWithApi(<ResizeHandle value={300} min={240} max={480} onChange={jest.fn()} onCommit={onCommit} label="Resize" />);
    await view;
    await act(async () => fireEvent(screen.getByTestId("drawer-resize"), "keyDown", { key: "ArrowLeft", preventDefault: jest.fn() }));
    expect(onCommit).toHaveBeenCalledWith(316);
  });

  const drawer = async (rtl: boolean) => {
    setRtl(rtl);
    // Hold the slide at its first frame: the value otherwise moves with the animation's frames,
    // which made this test depend on the runner's speed (seen red in #2249's CI).
    const timing = jest.spyOn(Animated, "timing").mockReturnValue({ start: jest.fn(), stop: jest.fn(), reset: jest.fn() });
    const { view } = renderWithApi(
      <ModalDrawer open onClose={jest.fn()} returnFocusTo={{ current: null }} label="Navigation">
        <Text>inside</Text>
      </ModalDrawer>,
    );
    await view;
    const t = (flat(screen.getByTestId("modal-drawer"))!.transform as Array<{ translateX: unknown }>)[0]!;
    timing.mockRestore();
    return t.translateX as number;
  };
  it("ModalDrawer slides in from the right under RTL", async () => {
    expect(await drawer(true)).toBeGreaterThan(0);
  });
  it("ModalDrawer slides in from the left otherwise", async () => {
    expect(await drawer(false)).toBeLessThan(0);
  });

  const rail = async (rtl: boolean) => {
    setRtl(rtl);
    const { view } = renderWithApi(<NavigationRail label="Navigation" expandLabel="Show" fab={null} destinations={[]} onExpand={jest.fn()} />);
    await view;
    return JSON.stringify(screen.toJSON());
  };
  it("the rail's expand icon points right in LTR", async () => {
    expect(await rail(false)).toMatch(/chevron-double-right|"right"/);
  });
  it("the rail's expand icon points left in RTL", async () => {
    expect(await rail(true)).toMatch(/chevron-double-left|"left"/);
  });

  const back = async (rtl: boolean) => {
    setRtl(rtl);
    const { view } = renderWithApi(<IconAction icon="arrow-left" mirrored label="Back" onPress={jest.fn()} testID="back" />);
    await view;
    return hasMirror();
  };
  it("a mirrored IconAction flips under RTL", async () => {
    expect(await back(true)).toBe(true);
  });
  it("a mirrored IconAction stays as drawn in LTR", async () => {
    expect(await back(false)).toBe(false);
  });
});
