// #3046: a reader's place survives the screen being mounted anew by opening or closing Changes.
import type { NativeScrollEvent, NativeSyntheticEvent } from "react-native";
import { act, renderHook } from "@testing-library/react-native";
import { sessionId } from "@micold/protocol";
import { useFollowBottom, type Scrollable } from "../../../../src/features/sessions/transcript/followBottom";
import { forgetReadingPlaces, holdReadingPlace, keepReadingPlace, readingPlace, type ReadingPlace } from "../../../../src/features/sessions/transcript/readingPlace";

const one = sessionId("s1");
const two = sessionId("s2");
const place: ReadingPlace = { seq: 7, offset: -3, from: 1, pages: 1, raw: false, latest: "9:0", unreadCount: 0 };

describe("reading place", () => {
  it("is kept for the session still shown, and forgotten when another or none is", () => {
    keepReadingPlace(one, place);
    forgetReadingPlaces(one);
    expect(readingPlace(one)).toEqual(place);
    forgetReadingPlaces(two);
    expect(readingPlace(one)).toBeUndefined();
    keepReadingPlace(one, place);
    forgetReadingPlaces(undefined);
    expect(readingPlace(one)).toBeUndefined();
  });

  it("is dropped for a reader back at the bottom", () => {
    keepReadingPlace(one, place);
    keepReadingPlace(one, undefined);
    expect(readingPlace(one)).toBeUndefined();
  });
});

describe("leaving the bottom again after a remount", () => {
  async function left(latest: string) {
    const view = await renderHook(({ newest }: { newest: string }) => useFollowBottom<Scrollable>(newest), { initialProps: { newest: "" } });
    const scrollToEnd = jest.fn();
    (view.result.current.ref as { current: Scrollable | null }).current = { scrollToEnd };
    await act(async () => view.result.current.leave(latest, 0));
    return { view, scrollToEnd };
  }

  it("does not follow, and has nothing unread when the same output loads again", async () => {
    const { view, scrollToEnd } = await left("9:0");
    await view.rerender({ newest: "9:0" });
    await act(async () => view.result.current.onContentSizeChange());
    expect(scrollToEnd).not.toHaveBeenCalled();
    expect(view.result.current.away).toBe(true);
    expect(view.result.current.unread).toBe(false);
  });

  it("has unread output that arrived while the view was away", async () => {
    const { view } = await left("9:0");
    await view.rerender({ newest: "10:0" });
    expect(view.result.current.unread).toBe(true);
    expect(view.result.current.unreadCount).toBe(1);
  });

  it("ignores scroll events while the place is being put back", async () => {
    const { view, scrollToEnd } = await left("9:0");
    view.result.current.holding.current = true;
    const atEnd = { contentOffset: { x: 0, y: 0 }, contentSize: { width: 300, height: 100 }, layoutMeasurement: { width: 300, height: 500 } };
    await act(async () => view.result.current.onScroll({ nativeEvent: atEnd } as unknown as NativeSyntheticEvent<NativeScrollEvent>));
    await act(async () => view.result.current.onContentSizeChange());
    expect(scrollToEnd).not.toHaveBeenCalled();
  });
});

describe("putting the place back", () => {
  beforeEach(() => jest.useFakeTimers());
  afterEach(() => jest.useRealTimers());

  /** A view at the page's top whose entry 7 stands 100 px down until it is scrolled. */
  function view() {
    const scroller = {
      scrollTop: 0,
      getBoundingClientRect: () => ({ top: 0 }),
      querySelector: () => ({ firstElementChild: { getBoundingClientRect: () => ({ top: 100 - scroller.scrollTop }) } }),
      addEventListener: jest.fn(),
      removeEventListener: jest.fn(),
    };
    return scroller;
  }

  it("scrolls until the entry stands where it stood", () => {
    const scroller = view();
    const done = jest.fn();
    holdReadingPlace(scroller as unknown as HTMLElement, place, () => true, done);
    jest.advanceTimersByTime(1000);
    expect(scroller.scrollTop).toBe(103);
    expect(done).toHaveBeenCalledWith(true);
  });

  it("leaves the view alone once it is no longer wanted", () => {
    const scroller = view();
    const done = jest.fn();
    holdReadingPlace(scroller as unknown as HTMLElement, place, () => false, done);
    jest.advanceTimersByTime(1000);
    expect(scroller.scrollTop).toBe(0);
    expect(done).toHaveBeenCalledTimes(1);
  });
});
