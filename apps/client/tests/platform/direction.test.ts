// 2232 T025 (FR-008): the page direction `isRtl()` reads: `dir` on the root first, an RTL `lang` when
// there is none, and false where there is no document.
import { act, renderHook } from "@testing-library/react-native";
import { isRtl, useIsRtl } from "../../src/platform/direction";

describe("isRtl", () => {
  const root = document.documentElement;
  afterEach(() => {
    root.removeAttribute("dir");
    root.removeAttribute("lang");
    jest.restoreAllMocks();
  });

  it("is false with neither dir nor an RTL lang", () => {
    expect(isRtl()).toBe(false);
    root.lang = "pl";
    expect(isRtl()).toBe(false);
  });

  it("is true for dir=rtl, read at call time", () => {
    expect(isRtl()).toBe(false);
    root.dir = "rtl";
    expect(isRtl()).toBe(true);
    root.dir = "ltr";
    expect(isRtl()).toBe(false);
  });

  it("falls back to an RTL language when dir is unset, and dir wins over it", () => {
    root.lang = "ar-EG";
    expect(isRtl()).toBe(true);
    root.dir = "ltr";
    expect(isRtl()).toBe(false);
  });

  it("is false where reading the root throws", () => {
    jest.spyOn(root, "getAttribute").mockImplementation(() => {
      throw new Error("blocked");
    });
    expect(isRtl()).toBe(false);
  });
});

describe("useIsRtl", () => {
  const root = document.documentElement;
  afterEach(() => {
    root.removeAttribute("dir");
    root.removeAttribute("lang");
  });

  it("re-renders when dir or lang changes after the first render", async () => {
    const { result } = await renderHook(() => useIsRtl());
    expect(result.current).toBe(false);
    await act(async () => root.setAttribute("dir", "rtl"));
    expect(result.current).toBe(true);
    await act(async () => root.removeAttribute("dir"));
    expect(result.current).toBe(false);
    await act(async () => root.setAttribute("lang", "he"));
    expect(result.current).toBe(true);
  });
});
