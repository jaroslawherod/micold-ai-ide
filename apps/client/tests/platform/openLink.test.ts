// #2061 T152 (M5g2): a link in terminal output opens in a new tab that gets no `window.opener`.
// #2377 T008 (FR-005): a markdown link opens through `openExternalLink`, which also takes mailto.
import { openExternalLink, openLink } from "../../src/platform/openLink";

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

describe("openExternalLink", () => {
  const original = window.open;
  let open: jest.Mock;
  beforeEach(() => {
    open = jest.fn(() => null);
    window.open = open as unknown as typeof window.open;
  });
  afterEach(() => {
    window.open = original;
  });

  it.each(["http://example.com/", "https://example.com/a?b=1", "mailto:a@b.c"])("opens %s in a new context with no opener and no referrer", (uri) => {
    openExternalLink(uri);
    expect(open).toHaveBeenCalledTimes(1);
    expect(open).toHaveBeenCalledWith(uri, "_blank", "noopener,noreferrer");
  });

  it.each(["javascript:alert(1)", "data:text/html,x", "./relative"])("opens nothing for %s", (uri) => {
    openExternalLink(uri);
    expect(open).not.toHaveBeenCalled();
  });

  it("keeps openLink to http and https: a mailto URI does nothing through it", () => {
    openLink(new MouseEvent("click"), "mailto:a@b.c");
    expect(open).not.toHaveBeenCalled();
  });
});
