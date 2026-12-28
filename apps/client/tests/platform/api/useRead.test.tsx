// #3109 (FR-006, FR-007): one life for every read of a section: asked once when its place is shown, its value
// kept while it is asked again, and asked again on a return only after a failure.
import { act, renderHook } from "@testing-library/react-native";
import { ApiError } from "@micold/protocol";
import React, { type ReactNode } from "react";
import { useLazyRead, useRead } from "../../../src/platform/api/useRead";
import { ShownContext } from "../../../src/platform/shown";

/** A read whose answers the test gives, in any order. */
function held() {
  const asks: { resolve(value: string): void; reject(err: unknown): void }[] = [];
  const read = jest.fn(() => new Promise<string>((resolve, reject) => asks.push({ resolve, reject })));
  return {
    read,
    answer: (at: number, value: string) => act(async () => asks[at]!.resolve(value)),
    fail: (at: number) => act(async () => asks[at]!.reject(new ApiError("timeout"))),
  };
}

describe("useLazyRead", () => {
  const lazy = async (read: () => Promise<string>) => (await renderHook(({ r }: { r: () => Promise<string> }) => useLazyRead(r), { initialProps: { r: read } }));

  it("asks nothing by itself, and once however often it is ensured", async () => {
    const { read, answer } = held();
    const { result } = await lazy(read);
    expect(read).not.toHaveBeenCalled();
    expect(result.current).toMatchObject({ value: undefined, failure: null, loading: false });
    await act(async () => {
      result.current.ensure();
      result.current.ensure();
    });
    expect(result.current.loading).toBe(true);
    await answer(0, "a");
    expect(result.current).toMatchObject({ value: "a", failure: null, loading: false });
    await act(async () => result.current.ensure());
    expect(read).toHaveBeenCalledTimes(1);
  });

  it("keeps the value on screen while it is read again", async () => {
    const { read, answer } = held();
    const { result } = await lazy(read);
    await act(async () => result.current.ensure());
    await answer(0, "a");
    await act(async () => result.current.reload());
    expect(result.current).toMatchObject({ value: "a", loading: true });
    await answer(1, "b");
    expect(result.current).toMatchObject({ value: "b", loading: false });
  });

  it("lands the latest read only", async () => {
    const { read, answer, fail } = held();
    const { result } = await lazy(read);
    await act(async () => result.current.ensure());
    await act(async () => result.current.reload());
    await act(async () => result.current.reload());
    await answer(0, "old");
    await fail(1);
    expect(result.current).toMatchObject({ value: undefined, failure: null, loading: true });
    await answer(2, "new");
    expect(result.current).toMatchObject({ value: "new", failure: null, loading: false });
  });

  it("drops the read under way when a save's answer is set", async () => {
    const { read, answer } = held();
    const { result } = await lazy(read);
    await act(async () => result.current.ensure());
    await act(async () => result.current.set("saved"));
    expect(result.current).toMatchObject({ value: "saved", loading: false });
    await answer(0, "older");
    expect(result.current.value).toBe("saved");
  });

  it("keeps the failure while it is asked again, and ends it with an answer", async () => {
    const { read, answer, fail } = held();
    const { result } = await lazy(read);
    await act(async () => result.current.ensure());
    await fail(0);
    expect(result.current).toMatchObject({ value: undefined, failure: "error.timeout", loading: false });
    await act(async () => result.current.ensure());
    expect(result.current).toMatchObject({ failure: "error.timeout", loading: true });
    await answer(1, "a");
    expect(result.current).toMatchObject({ value: "a", failure: null, loading: false });
  });

  it("starts over with a new read, and the old one's answer is dropped", async () => {
    const first = held();
    const second = held();
    const { result, rerender } = await lazy(first.read);
    await act(async () => result.current.ensure());
    await first.answer(0, "a");
    await act(async () => result.current.reload());
    await act(async () => rerender({ r: second.read }));
    expect(result.current).toMatchObject({ value: undefined, failure: null, loading: false });
    await first.answer(1, "late");
    expect(result.current.value).toBeUndefined();
    await act(async () => result.current.ensure());
    await second.answer(0, "b");
    expect(result.current.value).toBe("b");
  });
});

describe("useRead", () => {
  let shown = true;
  const wrapper = ({ children }: { children: ReactNode }) => <ShownContext.Provider value={shown}>{children}</ShownContext.Provider>;
  async function open(read: () => Promise<string>, first = true) {
    shown = first;
    const hook = await renderHook(({ r }: { r: () => Promise<string> }) => useRead(r), { initialProps: { r: read }, wrapper });
    const show = (value: boolean) => {
      shown = value;
      return act(async () => hook.rerender({ r: read }));
    };
    return { ...hook, show };
  }

  it("asks when it is shown, and not again on a return once it is there", async () => {
    const { read, answer } = held();
    const { show } = await open(read, false);
    expect(read).not.toHaveBeenCalled();
    await show(true);
    await answer(0, "a");
    await show(false);
    await show(true);
    expect(read).toHaveBeenCalledTimes(1);
  });

  it("lands an answer while hidden, and a return while it is asked sends no second request", async () => {
    const { read, answer } = held();
    const { result, show } = await open(read);
    await show(false);
    await show(true);
    expect(read).toHaveBeenCalledTimes(1);
    await show(false);
    await answer(0, "a");
    expect(result.current.value).toBe("a");
  });

  it("asks again on a return after a failure, not while hidden", async () => {
    const { read, answer, fail } = held();
    const { result, show } = await open(read);
    await fail(0);
    await show(false);
    expect(read).toHaveBeenCalledTimes(1);
    await show(true);
    expect(read).toHaveBeenCalledTimes(2);
    expect(result.current.failure).toBe("error.timeout");
    await answer(1, "a");
    expect(result.current).toMatchObject({ value: "a", failure: null });
  });

  it("asks again on a return after a reload that failed, with its value on screen all along", async () => {
    const { read, answer, fail } = held();
    const { result, show } = await open(read);
    await answer(0, "a");
    await act(async () => result.current.reload());
    await fail(1);
    expect(result.current).toMatchObject({ value: "a", failure: "error.timeout" });
    await show(false);
    await show(true);
    expect(read).toHaveBeenCalledTimes(3);
    expect(result.current.value).toBe("a");
    await answer(2, "b");
    expect(result.current).toMatchObject({ value: "b", failure: null });
  });

  it("asks a new read at once", async () => {
    const first = held();
    const second = held();
    const { result, rerender } = await open(first.read);
    await first.answer(0, "a");
    await act(async () => rerender({ r: second.read }));
    expect(second.read).toHaveBeenCalledTimes(1);
    await second.answer(0, "b");
    expect(result.current.value).toBe("b");
  });
});
