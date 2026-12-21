// 2377 T004 (FR-005, research R5): only http, https and mailto targets are links; everything else,
// including relative and anchor targets and obfuscated schemes, is inert text.
import { safeLinkTarget } from "../../src/components/markdown/linkPolicy";

describe("safeLinkTarget", () => {
  it.each([
    ["http://example.com/a", "http://example.com/a"],
    ["https://example.com/a?b=1", "https://example.com/a?b=1"],
    ["mailto:a@b.c", "mailto:a@b.c"],
    ["HTTPS://x", "HTTPS://x"],
    ["MailTo:a@b.c", "MailTo:a@b.c"],
    ["  http://x  ", "http://x"],
  ])("accepts %j as %j", (href, expected) => {
    expect(safeLinkTarget(href)).toBe(expected);
  });

  it.each([
    "foo/bar",
    "/x",
    "./rel",
    "#a",
    "javascript:alert(1)",
    "JaVaScRiPt:alert(1)",
    "data:text/html,<script>alert(1)</script>",
    "vbscript:msgbox(1)",
    "file:///etc/passwd",
    "",
    "   ",
    "java\tscript:alert(1)",
    "java\nscript:alert(1)",
    "java\0script:alert(1)",
    "ht\ttp://x",
    "\u0001http://x",
    "\u0000https://x",
    "http:",
    // A control character after a valid scheme (finding 1).
    "https://e.x/\u0001a",
    "mailto:a@b.c\u0000",
    "http://e.x/a\tb",
    "http://e.x/a\nb",
    "https://e.x/a\u007fb",
  ])("rejects %j", (href) => {
    expect(safeLinkTarget(href)).toBeNull();
  });
});
