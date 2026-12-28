// #3109 T001, T002 (US1, US3, FR-001, FR-010): the kit's tabs: a named tab list with one tab selected, a
// panel that belongs to its tab and is gone from view, focus and speech while hidden, and the keyboard:
// one tab stop, arrows that move the focus only, Enter and Space that open.
import React from "react";
import { ScrollView, StyleSheet, Text } from "react-native";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { AppTabPanel, AppTabs } from "../../src/ui";
import { isRtl } from "../../src/platform/direction";
import { useShown } from "../../src/platform/shown";
import { renderWithApi } from "../support/renderWithApi";

jest.mock("../../src/platform/direction", () => {
  const isRtl = jest.fn(() => false);
  return { isRtl, useIsRtl: () => isRtl() };
});
afterEach(() => (isRtl as jest.Mock).mockReturnValue(false));

const TABS = [
  { id: "a", label: "Alpha" },
  { id: "b", label: "Beta" },
  { id: "c", label: "Gamma" },
] as const;
type Id = (typeof TABS)[number]["id"];

async function row({ selected }: { selected: Id | undefined } = { selected: "b" }) {
  const onSelect = jest.fn();
  await renderWithApi(<AppTabs tabs={TABS} selected={selected} onSelect={onSelect} label="Sections" idPrefix="set" testIDPrefix="tab-" testID="row" />).view;
  return onSelect;
}
const tab = (id: Id) => screen.getByTestId(`tab-${id}`);
const key = async (name: string, at: Id, more: object = {}) => {
  const preventDefault = jest.fn();
  await act(async () => fireEvent(tab(at), "keyDown", { nativeEvent: { key: name, ...more }, preventDefault }));
  return preventDefault;
};
const focus = (id: Id) => act(async () => fireEvent(tab(id), "focus", { target: {} }));
const stops = () => TABS.filter((t) => tab(t.id).props.tabIndex === 0).map((t) => t.id);

describe("AppTabs", () => {
  it("is a named tab list with its tabs in order and one selected, which alone names its panel", async () => {
    await row();
    expect(screen.getByTestId("row").props).toMatchObject({ role: "tablist", accessibilityLabel: "Sections" });
    expect(screen.getAllByRole("tab").map((t) => t.props.accessibilityLabel)).toEqual(["Alpha", "Beta", "Gamma"]);
    expect(TABS.map((t) => tab(t.id).props.accessibilityState?.selected)).toEqual([false, true, false]);
    expect(TABS.map((t) => tab(t.id).props["aria-controls"])).toEqual([undefined, "set-panel-b", undefined]);
    const line = (id: Id) => StyleSheet.flatten(tab(id).props.style).borderBottomColor;
    expect(line("a")).toBe("transparent");
    expect(line("b")).not.toBe("transparent");
  });

  it("asks for the tab pressed", async () => {
    const onSelect = await row();
    await act(async () => fireEvent.press(tab("a")));
    expect(onSelect.mock.calls).toEqual([["a"]]);
  });

  it("is one tab stop: the selected tab, or the first with none selected", async () => {
    await row();
    expect(stops()).toEqual(["b"]);
  });

  it("stops at the first tab when none is selected", async () => {
    await row({ selected: undefined });
    expect(stops()).toEqual(["a"]);
    expect(screen.queryAllByRole("tab", { selected: true })).toEqual([]);
  });

  it.each([
    ["ArrowRight", "b", "c"],
    ["ArrowRight", "c", "a"],
    ["ArrowLeft", "b", "a"],
    ["ArrowLeft", "a", "c"],
    ["Home", "c", "a"],
    ["End", "a", "c"],
  ] as const)("moves the focus and nothing else on %s from %s", async (name, from, to) => {
    const onSelect = await row();
    await focus(from);
    expect(stops()).toEqual([from]);
    expect(await key(name, from)).toHaveBeenCalled();
    expect(stops()).toEqual([to]);
    expect(onSelect).not.toHaveBeenCalled();
    // Out of the row, the selected tab is the stop again.
    await act(async () => fireEvent(tab(to), "blur"));
    expect(stops()).toEqual(["b"]);
  });

  it("follows the reading direction", async () => {
    (isRtl as jest.Mock).mockReturnValue(true);
    await row();
    await focus("b");
    await key("ArrowLeft", "b");
    expect(stops()).toEqual(["c"]);
    await key("ArrowRight", "c");
    expect(stops()).toEqual(["b"]);
  });

  it("opens on Space once, not again while it is held, and does not scroll the page", async () => {
    const onSelect = await row();
    expect(await key(" ", "c")).toHaveBeenCalled();
    expect(await key(" ", "c", { repeat: true })).toHaveBeenCalled();
    expect(onSelect.mock.calls).toEqual([["c"]]);
  });

  it("leaves Enter to the press, other keys and the browser's own shortcuts alone", async () => {
    const onSelect = await row();
    await focus("b");
    for (const [name, more] of [["Enter", {}], ["x", {}], ["ArrowLeft", { altKey: true }], ["Home", { ctrlKey: true }], ["ArrowRight", { metaKey: true }]] as const) expect(await key(name, "b", more)).not.toHaveBeenCalled();
    expect(stops()).toEqual(["b"]);
    expect(onSelect).not.toHaveBeenCalled();
  });

  it("shows a focus ring on the tab the keyboard focused, not on one pressed", async () => {
    await row();
    await act(async () => fireEvent(tab("c"), "focus", { target: { matches: () => false } }));
    expect(StyleSheet.flatten(tab("c").props.style).outlineWidth).toBeUndefined();
    await focus("a");
    expect(StyleSheet.flatten(tab("a").props.style)).toMatchObject({ outlineWidth: 2 });
  });
});

function Shown() {
  return <Text testID="shown">{String(useShown())}</Text>;
}

describe("AppTabPanel", () => {
  const hidden = { includeHiddenElements: true };
  const panel = (props: object = {}) => (
    <AppTabPanel id="b" idPrefix="set" shown testID="panel" {...props}>
      <Shown />
    </AppTabPanel>
  );

  it("belongs to its tab, is a tab stop and tells its content that it is shown", async () => {
    await renderWithApi(panel()).view;
    const { props } = screen.getByTestId("panel");
    expect(props).toMatchObject({ role: "tabpanel", id: "set-panel-b", tabIndex: 0, "aria-labelledby": "set-tab-b" });
    expect(props["aria-label"]).toBeUndefined();
    expect(screen.getByTestId("shown")).toHaveTextContent("true");
  });

  it("takes a label of its own when it has no tab", async () => {
    await renderWithApi(panel({ label: "Users" })).view;
    const { props } = screen.getByTestId("panel");
    expect(props["aria-label"]).toBe("Users");
    expect(props["aria-labelledby"]).toBeUndefined();
  });

  it("hidden is out of view, focus and speech, stays mounted and tells its content", async () => {
    await renderWithApi(panel({ shown: false })).view;
    expect(screen.queryByTestId("panel")).toBeNull();
    expect(StyleSheet.flatten(screen.getByTestId("panel", hidden).props.style).display).toBe("none");
    expect(screen.getByTestId("shown", hidden)).toHaveTextContent("false");
  });

  it("comes back where it was left, also when a scroll of before is told late, after it was hidden", async () => {
    const scrollTo = jest.spyOn(ScrollView.prototype as unknown as { scrollTo(to: object): void }, "scrollTo");
    const { view, rerender } = renderWithApi(panel());
    await view;
    // react-native-web tells the end of a scroll 100 ms later, to the handler of that time, with the place of now.
    const { onScroll } = screen.getByTestId("panel").props;
    const scrolled = (y: number) => act(async () => onScroll({ nativeEvent: { contentOffset: { y } } }));
    await scrolled(420);
    await act(async () => rerender(panel({ shown: false })));
    await scrolled(0);
    scrollTo.mockClear();
    await act(async () => rerender(panel()));
    expect(scrollTo.mock.calls).toEqual([[{ y: 420, animated: false }]]);
  });

  it("content outside a panel counts as shown", async () => {
    await renderWithApi(<Shown />).view;
    expect(screen.getByTestId("shown")).toHaveTextContent("true");
  });

  it("shows a ring for its own keyboard focus, not for a control's in it", async () => {
    await renderWithApi(panel()).view;
    const ring = () => StyleSheet.flatten(screen.getByTestId("panel").props.style).outlineWidth;
    const own = { matches: () => true };
    const focused = (target: object, currentTarget: object) => act(async () => fireEvent(screen.getByTestId("panel"), "focus", { target, currentTarget }));
    await focused({ matches: () => true }, own);
    expect(ring()).toBeUndefined();
    await focused(own, own);
    expect(ring()).toBe(2);
    await act(async () => fireEvent(screen.getByTestId("panel"), "blur", { target: own, currentTarget: own }));
    expect(ring()).toBeUndefined();
    // A press on its empty space focuses it too, with no ring.
    const pressed = { matches: () => false };
    await focused(pressed, pressed);
    expect(ring()).toBeUndefined();
  });
});
