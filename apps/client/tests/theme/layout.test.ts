import { BREAKPOINT, isWide } from "../../src/theme/layout";

describe("layout helpers", () => {
  it("treats the 600 breakpoint as the first wide width", () => {
    expect(BREAKPOINT).toBe(600);
    expect(isWide(599)).toBe(false);
    expect(isWide(600)).toBe(true);
  });
});
