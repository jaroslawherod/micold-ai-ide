// 2232 T025 (FR-008): the page direction `isRtl()` reads: `dir` on the root first, an RTL `lang` when
// there is none, and false where there is no document.
import { isRtl } from "../../src/platform/direction";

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
