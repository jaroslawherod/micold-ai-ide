// #1729 T035 (FR-021): the clipboard helper uses the async clipboard, then the hidden-field fallback,
// and says when neither worked.
import { copyText } from "../../src/platform/clipboard";

const original = Object.getOwnPropertyDescriptor(globalThis.navigator, "clipboard");
afterEach(() => {
  if (original) Object.defineProperty(globalThis.navigator, "clipboard", original);
  else delete (globalThis.navigator as unknown as Record<string, unknown>).clipboard;
  jest.restoreAllMocks();
});
const setClipboard = (value: unknown) => Object.defineProperty(globalThis.navigator, "clipboard", { value, configurable: true });

describe("copyText", () => {
  it("writes through the async clipboard", async () => {
    const writeText = jest.fn().mockResolvedValue(undefined);
    setClipboard({ writeText });
    await expect(copyText("mce_x")).resolves.toBe(true);
    expect(writeText).toHaveBeenCalledWith("mce_x");
  });

  it("falls back to a hidden field when the clipboard refuses", async () => {
    setClipboard({ writeText: jest.fn().mockRejectedValue(new Error("denied")) });
    const exec = jest.fn().mockReturnValue(true);
    (document as unknown as { execCommand: unknown }).execCommand = exec;
    await expect(copyText("mce_x")).resolves.toBe(true);
    expect(exec).toHaveBeenCalledWith("copy");
    expect(document.querySelector("textarea")).toBeNull();
  });

  it("falls back when there is no clipboard, and reports a failure of both", async () => {
    setClipboard(undefined);
    (document as unknown as { execCommand: unknown }).execCommand = jest.fn().mockReturnValue(false);
    await expect(copyText("mce_x")).resolves.toBe(false);
  });
});
