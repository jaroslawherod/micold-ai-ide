// 2174 FR-027 (Review A M1b F2): the transcript follows its newest entry until the user scrolls up,
// and again after a send.
import type { NativeScrollEvent, NativeSyntheticEvent } from "react-native";
import { act, renderHook } from "@testing-library/react-native";
import { atBottom, FOLLOW_SLACK, useFollowBottom, type Scrollable } from "../../src/features/transcript/followBottom";

const at = (y: number, content = 2000, view = 500) => ({ contentOffset: { x: 0, y }, contentSize: { width: 300, height: content }, layoutMeasurement: { width: 300, height: view } });
const scrolled = (y: number) => ({ nativeEvent: at(y) }) as unknown as NativeSyntheticEvent<NativeScrollEvent>;

async function setup() {
  const { result } = await renderHook(() => useFollowBottom<Scrollable>());
  const scrollToEnd = jest.fn();
  (result.current.ref as { current: Scrollable | null }).current = { scrollToEnd };
  return { hook: result.current, scrollToEnd };
}

describe("follow the bottom", () => {
  it("counts a position within the slack of the end as the bottom", () => {
    expect(atBottom(at(1500))).toBe(true);
    expect(atBottom(at(1500 - FOLLOW_SLACK))).toBe(true);
    expect(atBottom(at(1500 - FOLLOW_SLACK - 1))).toBe(false);
  });

  it("scrolls to the end when content grows, from the start", async () => {
    const { hook, scrollToEnd } = await setup();
    await act(async () => hook.onContentSizeChange());
    expect(scrollToEnd).toHaveBeenCalledTimes(1);
  });

  it("stops following once the user scrolls up, and follows again back at the bottom", async () => {
    const { hook, scrollToEnd } = await setup();
    await act(async () => hook.onScroll(scrolled(200)));
    await act(async () => hook.onContentSizeChange());
    expect(scrollToEnd).not.toHaveBeenCalled();
    await act(async () => hook.onScroll(scrolled(1500)));
    await act(async () => hook.onContentSizeChange());
    expect(scrollToEnd).toHaveBeenCalledTimes(1);
  });

  it("follows again after a send, while scrolled up", async () => {
    const { hook, scrollToEnd } = await setup();
    await act(async () => hook.onScroll(scrolled(200)));
    await act(async () => hook.follow());
    await act(async () => hook.onContentSizeChange());
    expect(scrollToEnd).toHaveBeenCalledTimes(2);
  });
});
