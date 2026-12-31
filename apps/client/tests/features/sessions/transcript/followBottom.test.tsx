// 2174 FR-027 (Review A M1b F2): the transcript follows its newest entry until the user scrolls up,
// and again after a send.
import type { NativeScrollEvent, NativeSyntheticEvent } from "react-native";
import { act, renderHook } from "@testing-library/react-native";
import { atBottom, FOLLOW_SLACK, useFollowBottom, type Scrollable } from "../../../../src/features/sessions/transcript/followBottom";

const at = (y: number, content = 2000, view = 500) => ({ contentOffset: { x: 0, y }, contentSize: { width: 300, height: content }, layoutMeasurement: { width: 300, height: view } });
const scrolled = (y: number) => ({ nativeEvent: at(y) }) as unknown as NativeSyntheticEvent<NativeScrollEvent>;

async function setup() {
  const { result } = await renderHook(() => useFollowBottom<Scrollable>(""));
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

  // The scroll event of a view that shrank can come before its layout: same offset, no user involved.
  it("keeps following when the view shrinks under the offset it had", async () => {
    const { result } = await renderHook(() => useFollowBottom<Scrollable>(""));
    const scrollToEnd = jest.fn();
    (result.current.ref as { current: Scrollable | null }).current = { scrollToEnd };
    await act(async () => result.current.onScroll(scrolled(1500)));
    await act(async () => result.current.onScroll({ nativeEvent: at(1500, 2000, 400) } as unknown as NativeSyntheticEvent<NativeScrollEvent>));
    await act(async () => result.current.onContentSizeChange());
    expect(scrollToEnd).toHaveBeenCalledTimes(1);
    expect(result.current.away).toBe(false);
  });

  // #3377: the layout comes a task later than the resize, so the shrunk view can report itself twice.
  it("keeps following when the shrunk view reports twice before its layout", async () => {
    const { hook, scrollToEnd } = await setup();
    const shrunk = { nativeEvent: at(1500, 2000, 400) } as unknown as NativeSyntheticEvent<NativeScrollEvent>;
    await act(async () => hook.onScroll(scrolled(1500)));
    await act(async () => hook.onScroll(shrunk));
    await act(async () => hook.onScroll(shrunk));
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

  it("marks the view away, with new output unread, while scrolled up, and clears both on the jump (#2251)", async () => {
    const { result, rerender } = await renderHook(({ latest }: { latest: string }) => useFollowBottom<Scrollable>(latest), { initialProps: { latest: "1" } });
    const scrollToEnd = jest.fn();
    (result.current.ref as { current: Scrollable | null }).current = { scrollToEnd };
    expect(result.current.away).toBe(false);
    await act(async () => result.current.onScroll(scrolled(200)));
    expect(result.current.away).toBe(true);
    expect(result.current.unread).toBe(false);
    await act(async () => rerender({ latest: "2" }));
    expect(result.current.unread).toBe(true);
    expect(scrollToEnd).not.toHaveBeenCalled();
    await act(async () => result.current.follow());
    expect(result.current).toMatchObject({ away: false, unread: false });
    expect(scrollToEnd).toHaveBeenCalledTimes(1);
  });

  it("clears away when the user scrolls back to the bottom (#2251)", async () => {
    const { result } = await renderHook(() => useFollowBottom<Scrollable>(""));
    await act(async () => result.current.onScroll(scrolled(200)));
    await act(async () => result.current.onContentSizeChange());
    await act(async () => result.current.onScroll(scrolled(1500)));
    expect(result.current).toMatchObject({ away: false, unread: false });
  });
});

describe("unread follows new output, not size", () => {
  async function scrolledUp() {
    const rendered = await renderHook(({ latest }: { latest: string }) => useFollowBottom<Scrollable>(latest), { initialProps: { latest: "1" } });
    (rendered.result.current.ref as { current: Scrollable | null }).current = { scrollToEnd: jest.fn() };
    await act(async () => rendered.result.current.onScroll(scrolled(200)));
    return rendered;
  }

  it("is not set by content changing size, as a part mounting does", async () => {
    const { result } = await scrolledUp();
    await act(async () => result.current.onContentSizeChange());
    expect(result.current.unread).toBe(false);
  });

  it("is set by a new entry", async () => {
    const { result, rerender } = await scrolledUp();
    await act(async () => rerender({ latest: "2" }));
    expect(result.current.unread).toBe(true);
  });
});

describe("the count of new output while away (#2890)", () => {
  it("counts each new output since leaving the bottom, and resets on the jump or back at the bottom", async () => {
    const { result, rerender } = await renderHook(({ latest }: { latest: string }) => useFollowBottom<Scrollable>(latest), { initialProps: { latest: "1" } });
    (result.current.ref as { current: Scrollable | null }).current = { scrollToEnd: jest.fn() };
    await act(async () => rerender({ latest: "2" }));
    expect(result.current.unreadCount).toBe(0); // following: nothing is unread
    await act(async () => result.current.onScroll(scrolled(200)));
    await act(async () => rerender({ latest: "3" }));
    await act(async () => rerender({ latest: "4" }));
    expect(result.current.unreadCount).toBe(2);
    await act(async () => result.current.follow());
    expect(result.current.unreadCount).toBe(0);
    await act(async () => result.current.onScroll(scrolled(200)));
    await act(async () => rerender({ latest: "5" }));
    expect(result.current.unreadCount).toBe(1);
    await act(async () => result.current.onScroll(scrolled(1500)));
    expect(result.current.unreadCount).toBe(0);
  });
});
