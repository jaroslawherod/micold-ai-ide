/**
 * @jest-environment node
 */
// 2174 T052 (SC-014): a colour literal in a style outside `src/theme/` fails the client's lint, the
// same literal in the theme does not, and the physical-layout rule still fires beside it. ESLint runs
// as the CLI does, in a child process, over fixture sources given on stdin.
import { execFileSync } from "child_process";
import path from "path";

const client = path.resolve(__dirname, "../..");
const eslintBin = path.join(client, "node_modules/eslint/bin/eslint.js");

interface Message {
  ruleId: string | null;
  message: string;
}

function lint(source: string, file: string): Message[] {
  let out: string;
  try {
    out = execFileSync(process.execPath, [eslintBin, "--format", "json", "--stdin", "--stdin-filename", file], {
      cwd: client,
      input: source,
      encoding: "utf8",
    });
  } catch (e) {
    // ESLint exits 1 when it reports an error; its JSON is still on stdout.
    out = (e as { stdout: string }).stdout;
  }
  const [result] = JSON.parse(out) as { messages: Message[] }[];
  return result!.messages;
}

const colourErrors = (source: string, file: string) =>
  lint(source, file).filter((m) => m.ruleId === "no-restricted-syntax" && /colou?r/i.test(m.message));

const FEATURE = "src/features/lintFixture/Fixture.tsx";
const THEME = "src/theme/lintFixture.ts";

describe("colour-literal lint (SC-014)", () => {
  it.each([
    ["a hex colour", `export const s = { color: "#ff0000" };`],
    ["a short hex colour", `export const s = { backgroundColor: "#fff" };`],
    ["an rgb() colour", `export const s = { borderColor: "rgb(0, 0, 0)" };`],
    ["an rgba() colour", `export const s = { backgroundColor: "rgba(0,0,0,0.5)" };`],
    ["a named colour", `export const s = { color: "white" };`],
    ["a JSX colour prop", `import React from "react"; import { ActivityIndicator } from "react-native"; export const A = () => <ActivityIndicator color="#123456" />;`],
  ])("reports %s outside the theme", (_what, source) => {
    expect(colourErrors(source, FEATURE)).toHaveLength(1);
  });

  it("allows the same literals inside src/theme/", () => {
    expect(colourErrors(`export const s = { color: "#ff0000", borderColor: "rgb(0,0,0)", tint: "white" };`, THEME)).toEqual([]);
  });

  it("allows theme references and transparent", () => {
    expect(colourErrors(`export const f = (theme: { colors: { primary: string } }) => ({ color: theme.colors.primary, backgroundColor: "transparent" });`, FEATURE)).toEqual([]);
  });

  it("still reports physical layout, outside and inside the theme", () => {
    for (const file of [FEATURE, THEME]) {
      const messages = lint(`export const s = { marginLeft: 4 };`, file);
      expect(messages.some((m) => m.ruleId === "no-restricted-syntax" && /logical/.test(m.message))).toBe(true);
    }
  });
});
