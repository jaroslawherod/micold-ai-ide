// #2208: Enter sends in the composer on the web, except on a touch-only device, where a hardware
// keyboard cannot be told apart from the on-screen one; native keeps Enter as a new line.
import { Platform } from "react-native";
import { enterSends } from "../../src/platform/composerKeys";

jest.mock("react-native", () => ({ Platform: { OS: "web" } }));

const original = window.matchMedia;
afterEach(() => {
  window.matchMedia = original;
  Platform.OS = "web";
});

function device(touchOnly: boolean | "missing", os: "web" | "ios" = "web") {
  if (touchOnly === "missing") delete (window as { matchMedia?: unknown }).matchMedia;
  else window.matchMedia = jest.fn((q: string) => ({ matches: touchOnly && q === "(hover: none) and (pointer: coarse)" })) as unknown as typeof window.matchMedia;
  Platform.OS = os;
}

describe("enterSends", () => {
  it("is true on the web with a fine pointer or hover", () => {
    device(false);
    expect(enterSends()).toBe(true);
  });
  it("is true on the web when matchMedia is missing", () => {
    device("missing");
    expect(enterSends()).toBe(true);
  });
  it("is false on a touch-only device", () => {
    device(true);
    expect(enterSends()).toBe(false);
  });
  it("is false on native", () => {
    device(false, "ios");
    expect(enterSends()).toBe(false);
  });
});
