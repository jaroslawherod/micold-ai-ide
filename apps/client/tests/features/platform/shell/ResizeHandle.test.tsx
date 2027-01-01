// 2174 T107 (FR-026, US7 scenarios 1–2, contracts/client-ui.md ResizeHandle): the drawer's edge as a
// vertical separator whose width the arrow keys change by a step, clamped, mirrored right to left.
import React from "react";
import { act, fireEvent, screen } from "@testing-library/react-native";
import { ResizeHandle } from "../../../../src/features/platform/shell/ResizeHandle";
import { renderWithApi } from "../../../support/renderWithApi";

async function show(value: number, rtl = false) {
  const onChange = jest.fn();
  const onCommit = jest.fn();
  const { view } = renderWithApi(<ResizeHandle value={value} min={240} max={480} onChange={onChange} onCommit={onCommit} label="Resize navigation" rtl={rtl} />);
  await view;
  return { onChange, onCommit, handle: screen.getByTestId("drawer-resize") };
}

const key = async (handle: unknown, k: string) => {
  const preventDefault = jest.fn();
  await act(async () => fireEvent(handle as never, "keyDown", { key: k, preventDefault }));
  return preventDefault;
};

describe("ResizeHandle", () => {
  it("is a named vertical separator carrying its bounds and value", async () => {
    const { handle } = await show(300);
    expect(handle.props.role).toBe("separator");
    expect(handle.props["aria-orientation"]).toBe("vertical");
    expect(handle.props["aria-valuemin"]).toBe(240);
    expect(handle.props["aria-valuemax"]).toBe(480);
    expect(handle.props["aria-valuenow"]).toBe(300);
    expect(handle.props["aria-label"]).toBe("Resize navigation");
    expect(handle.props.tabIndex).toBe(0);
  });

  it("Right widens and Left narrows by 16, committing each change", async () => {
    const { handle, onChange, onCommit } = await show(300);
    expect(await key(handle, "ArrowRight")).toHaveBeenCalled();
    await key(handle, "ArrowLeft");
    expect(onChange.mock.calls).toEqual([[316], [284]]);
    expect(onCommit.mock.calls).toEqual([[316], [284]]);
  });

  it("clamps to the bounds, and Home and End go to them", async () => {
    const { handle, onCommit } = await show(470);
    await key(handle, "ArrowRight");
    await key(handle, "Home");
    await key(handle, "End");
    expect(onCommit.mock.calls).toEqual([[480], [240], [480]]);
    const low = await show(250);
    await key(low.handle, "ArrowLeft");
    expect(low.onCommit.mock.calls).toEqual([[240]]);
  });

  it("mirrors Left and Right right to left, where the drawer's edge is its left", async () => {
    const { handle, onCommit } = await show(300, true);
    await key(handle, "ArrowLeft");
    await key(handle, "ArrowRight");
    expect(onCommit.mock.calls).toEqual([[316], [284]]);
  });

  it("leaves other keys, and modified arrows (Alt+Left is Back), alone", async () => {
    const { handle, onCommit } = await show(300);
    expect(await key(handle, "a")).not.toHaveBeenCalled();
    const preventDefault = jest.fn();
    await act(async () => fireEvent(handle as never, "keyDown", { key: "ArrowLeft", altKey: true, preventDefault }));
    expect(preventDefault).not.toHaveBeenCalled();
    expect(onCommit).not.toHaveBeenCalled();
  });

  it("on a start edge widens toward the start, mirrored right to left", async () => {
    for (const [rtl, wider, narrower] of [[false, "ArrowLeft", "ArrowRight"], [true, "ArrowRight", "ArrowLeft"]] as const) {
      const onCommit = jest.fn();
      const { view } = renderWithApi(<ResizeHandle edge="start" value={300} min={240} max={480} onChange={jest.fn()} onCommit={onCommit} label="Resize" rtl={rtl} />);
      await view;
      const handle = screen.getByTestId("drawer-resize");
      await key(handle, wider);
      await key(handle, narrower);
      expect(onCommit.mock.calls).toEqual([[316], [284]]);
      await act(async () => (await view).unmount());
    }
  });

  it("drags a start edge: toward the start is wider", async () => {
    const onCommit = jest.fn();
    const { view } = renderWithApi(<ResizeHandle edge="start" value={300} min={240} max={480} onChange={jest.fn()} onCommit={onCommit} label="Resize" rtl={false} />);
    await view;
    const handle = screen.getByTestId("drawer-resize");
    const pointer = (name: string, clientX: number) => act(async () => fireEvent(handle, name, { button: 0, pointerId: 1, clientX, currentTarget: {}, preventDefault: () => {} }));
    await pointer("pointerDown", 500);
    await pointer("pointerMove", 460);
    await pointer("pointerUp", 460);
    expect(onCommit.mock.calls).toEqual([[340]]);
  });

  it("resets on Enter and a double click, where a reset is given", async () => {
    const onReset = jest.fn();
    const onCommit = jest.fn();
    const { view } = renderWithApi(<ResizeHandle value={300} min={240} max={480} onChange={jest.fn()} onCommit={onCommit} onReset={onReset} label="Resize" rtl={false} />);
    await view;
    const handle = screen.getByTestId("drawer-resize");
    expect(await key(handle, "Enter")).toHaveBeenCalled();
    await act(async () => fireEvent(handle, "click", { detail: 1 }));
    await act(async () => fireEvent(handle, "click", { detail: 2 }));
    expect(onReset).toHaveBeenCalledTimes(2);
    expect(onCommit).not.toHaveBeenCalled();
  });

  it("does not reset on the second of two quick drags", async () => {
    const onReset = jest.fn();
    const { view } = renderWithApi(<ResizeHandle value={300} min={240} max={480} onChange={jest.fn()} onCommit={jest.fn()} onReset={onReset} label="Resize" rtl={false} />);
    await view;
    const handle = screen.getByTestId("drawer-resize");
    const pointer = (name: string, clientX: number) => act(async () => fireEvent(handle, name, { button: 0, pointerId: 1, clientX, currentTarget: {}, preventDefault: () => {} }));
    await pointer("pointerDown", 500);
    await pointer("pointerMove", 540);
    await pointer("pointerUp", 540);
    await act(async () => fireEvent(handle, "click", { detail: 2 }));
    expect(onReset).not.toHaveBeenCalled();
  });

  it("leaves Enter alone without a reset", async () => {
    const { handle } = await show(300);
    expect(await key(handle, "Enter")).not.toHaveBeenCalled();
  });
});
