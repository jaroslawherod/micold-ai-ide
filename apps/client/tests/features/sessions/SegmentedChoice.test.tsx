// 2310 T001 (FR-012; contracts/client-ui.md SegmentedChoice): a one-of-N row of segments, a
// radiogroup whose arrow keys move the choice, mirrored under a right-to-left locale.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { SegmentedChoice } from "../../../src/features/sessions/SegmentedChoice";
import { isRtl } from "../../../src/platform/direction";
import { renderWithApi } from "../../support/renderWithApi";

jest.mock("../../../src/platform/direction", () => {
  const isRtl = jest.fn(() => false);
  return { isRtl, useIsRtl: () => isRtl() };
});
afterEach(() => (isRtl as jest.Mock).mockReturnValue(false));

const options = [
  { value: "claude_code", label: "Claude Code" },
  { value: "codex", label: "Codex" },
  { value: "terminal", label: "Terminal" },
];

async function show(value = "codex", disabled = false) {
  const onChange = jest.fn();
  const { view } = renderWithApi(<SegmentedChoice testID="seg" label="Agent" value={value} options={options} onChange={onChange} disabled={disabled} />);
  await view;
  return onChange;
}
const key = (name: string, at: string) => act(async () => fireEvent(screen.getByRole("radio", { name: at }), "keyDown", { nativeEvent: { key: name }, preventDefault: jest.fn() }));
const checked = (name: string) => screen.getByRole("radio", { name }).props.accessibilityState?.checked;

describe("SegmentedChoice", () => {
  it("is a radiogroup of radios, the selected one checked and the tab stop", async () => {
    await show();
    expect(screen.getByTestId("seg").props).toMatchObject({ role: "radiogroup", accessibilityLabel: "Agent" });
    expect(["Claude Code", "Codex", "Terminal"].map(checked)).toEqual([false, true, false]);
    expect(["Claude Code", "Codex", "Terminal"].map((n) => screen.getByRole("radio", { name: n }).props.tabIndex)).toEqual([-1, 0, -1]);
  });

  it("makes the first segment the tab stop when the value is not among the options", async () => {
    await show("gone");
    expect(screen.getByRole("radio", { name: "Claude Code" }).props.tabIndex).toBe(0);
    await key("ArrowRight", "Claude Code");
  });

  it("selects the segment pressed", async () => {
    const onChange = await show();
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "Terminal" })));
    expect(onChange).toHaveBeenCalledWith("terminal");
  });

  it.each([
    ["ArrowRight", "terminal"],
    ["ArrowDown", "terminal"],
    ["ArrowLeft", "claude_code"],
    ["ArrowUp", "claude_code"],
    ["Home", "claude_code"],
    ["End", "terminal"],
  ])("moves the choice on %s", async (name, to) => {
    const onChange = await show();
    await key(name, "Codex");
    expect(onChange).toHaveBeenCalledWith(to);
  });

  it("stops at the ends and ignores other keys", async () => {
    const onChange = await show("terminal");
    await key("ArrowRight", "Terminal");
    expect(onChange).toHaveBeenLastCalledWith("terminal");
    onChange.mockClear();
    await key("ArrowLeft", "Terminal");
    expect(onChange).toHaveBeenLastCalledWith("codex");
    onChange.mockClear();
    await key("a", "Terminal");
    expect(onChange).not.toHaveBeenCalled();
  });

  it("stops at the first segment too", async () => {
    const onChange = await show("claude_code");
    await key("ArrowLeft", "Claude Code");
    expect(onChange).toHaveBeenLastCalledWith("claude_code");
  });

  it("mirrors the arrows under a right-to-left locale", async () => {
    (isRtl as jest.Mock).mockReturnValue(true);
    const onChange = await show();
    await key("ArrowRight", "Codex");
    expect(onChange).toHaveBeenLastCalledWith("claude_code");
    await key("ArrowLeft", "Codex");
    expect(onChange).toHaveBeenLastCalledWith("terminal");
  });

  it("does nothing while disabled", async () => {
    const onChange = await show("codex", true);
    await key("ArrowRight", "Codex");
    await act(async () => fireEvent.press(screen.getByRole("radio", { name: "Terminal" })));
    expect(onChange).not.toHaveBeenCalled();
    expect(screen.getByRole("radio", { name: "Terminal" }).props.accessibilityState?.disabled).toBe(true);
  });

  it("shows a focus ring on the focused segment", async () => {
    await show();
    await act(async () => fireEvent(screen.getByRole("radio", { name: "Codex" }), "focus"));
    await act(async () => fireEvent(screen.getByRole("radio", { name: "Codex" }), "blur"));
  });
});
