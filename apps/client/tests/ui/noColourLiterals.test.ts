/**
 * @jest-environment node
 */
// 2296 T003 (FR-009): the redesigned transcript components take every colour from the theme tokens: a
// hex or `rgb(` literal inside a quoted string fails. Comments are stripped first (the `#2061`
// citation in TranscriptHeader's first line is one); every listed file must exist, so a moved component fails here.
import fs from "fs";
import path from "path";

const FILES = ["features/sessions/transcript/ToolCard.tsx", "features/sessions/transcript/StatusPill.tsx", "features/sessions/transcript/SplitSendButton.tsx", "features/sessions/transcript/AvatarMark.tsx", "features/sessions/transcript/TranscriptHeader.tsx", "features/sessions/transcript/TranscriptView.tsx", "features/sessions/transcript/Composer.tsx", "features/sessions/transcript/PermissionCard.tsx", "features/sessions/transcript/markdown/Markdown.tsx", "features/sessions/transcript/markdown/blocks.tsx", "features/sessions/transcript/markdown/inline.tsx", "features/sessions/transcript/markdown/CodeBlock.tsx"];
const LITERAL = /(["'`])[^"'`\n]*(#[0-9a-fA-F]{3,8}\b|rgba?\()[^"'`\n]*\1/;

function strip(source: string): string {
  return source.replace(/\/\*[\s\S]*?\*\//g, "").replace(/(^|[^:"'`])\/\/.*$/gm, "$1");
}

describe("no colour literals in the transcript components", () => {
  it("catches a literal and ignores comments", () => {
    expect(LITERAL.test(strip('const c = { color: "#fff" };'))).toBe(true);
    expect(LITERAL.test(strip('const c = "rgb(0,0,0)";'))).toBe(true);
    expect(LITERAL.test(strip("// see #2061 and #abcdef\nconst a = 1; /* \"#fff\" */"))).toBe(false);
  });

  it.each(FILES)("%s", (file) => {
    const full = path.resolve(__dirname, "../../src", file);
    expect(fs.existsSync(full)).toBe(true);
    expect(LITERAL.test(strip(fs.readFileSync(full, "utf8")))).toBe(false);
  });
});
