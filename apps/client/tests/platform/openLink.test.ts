// #2061 T152 (M5g2): a link in terminal output opens in a new tab that gets no `window.opener`.
import { openLink } from "../../src/platform/openLink";

describe("openLink", () => {
  const original = window.open;
  afterEach(() => {
    window.open = original;
  });

  it("opens the URL in a new tab with noopener and noreferrer", () => {
    const open = jest.fn(() => null);
    window.open = open as unknown as typeof window.open;
    openLink(new MouseEvent("click"), "https://example.com/a?b=1");
    expect(open).toHaveBeenCalledWith("https://example.com/a?b=1", "_blank", "noopener,noreferrer");
  });

  it("opens nothing that is not http or https", () => {
    const open = jest.fn(() => null);
    window.open = open as unknown as typeof window.open;
    openLink(new MouseEvent("click"), "javascript:alert(1)");
    openLink(new MouseEvent("click"), "file:///etc/passwd");
    expect(open).not.toHaveBeenCalled();
  });
});
