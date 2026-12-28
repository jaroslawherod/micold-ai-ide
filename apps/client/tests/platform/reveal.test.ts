// #3109 T002 (FR-011): `reveal` along the inline axis brings a tab into its row, and moves that row only.
import { reveal } from "../../src/platform/reveal";

const row = () => ({ scrollLeft: 50, scrollTop: 7, clientWidth: 100, scrollWidth: 400, clientHeight: 40, scrollHeight: 40, overflowX: "auto", getBoundingClientRect: () => ({ top: 0, bottom: 40, left: 0, right: 100 }) });
const tabAt = (left: number, list: object) => ({ parentElement: { clientWidth: 400, scrollWidth: 400, parentElement: list }, getBoundingClientRect: () => ({ top: 0, bottom: 40, left, right: left + 30 }) });

describe("reveal along the inline axis", () => {
  it("scrolls the row as far as the tab needs, in whole pixels, and not when it is in view", () => {
    const list = row();
    reveal(tabAt(-20.5, list), "inline");
    expect(list.scrollLeft).toBe(29);
    reveal(tabAt(90.2, list), "inline");
    expect(list.scrollLeft).toBe(50);
    reveal(tabAt(10, list), "inline");
    expect(list.scrollLeft).toBe(50);
    expect(list.scrollTop).toBe(7);
  });

  it("follows a right-to-left row, whose offset is negative", () => {
    const list = { ...row(), scrollLeft: 0 };
    reveal(tabAt(-60, list), "inline");
    expect(list.scrollLeft).toBe(-60);
  });

  it("leaves a row that does not scroll sideways, and a list that scrolls down only", () => {
    const fits = { ...row(), scrollWidth: 100 };
    reveal(tabAt(120, fits), "inline");
    expect(fits.scrollLeft).toBe(50);
    const down = { ...row(), overflowX: "hidden" };
    reveal(tabAt(120, down), "inline");
    expect(down.scrollLeft).toBe(50);
    expect(() => [reveal({}, "inline"), reveal(null, "inline")]).not.toThrow();
  });
});
