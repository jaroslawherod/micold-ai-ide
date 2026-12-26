/**
 * @jest-environment node
 */
// 2381 M4: raw radii, spacing and type values in a style outside the token layer fail the client's
// lint; scale values, 0 and tokens pass; Paper's Button/TextInput/Dialog/Text/Surface/Card are
// importable only inside the kit. ESLint runs as the CLI does, over fixture sources on stdin.
// The baseline file may only shrink (M5 prunes it, M6 deletes it).
import { execFileSync } from "child_process";
import fs from "fs";
import path from "path";

const client = path.resolve(__dirname, "../..");
const eslintBin = path.join(client, "node_modules/eslint/bin/eslint.js");

interface Message {
  ruleId: string | null;
  message: string;
  line: number;
}

function lint(source: string, file: string): Message[] {
  let out: string;
  try {
    out = execFileSync(
      process.execPath,
      [eslintBin, "--format", "json", "--stdin", "--stdin-filename", file],
      { cwd: client, input: source, encoding: "utf8" },
    );
  } catch (e) {
    out = (e as { stdout: string }).stdout;
  }
  const [result] = JSON.parse(out) as { messages: Message[] }[];
  return result!.messages;
}

const FEATURE = "src/features/lintFixture/Fixture.tsx";
const KIT = "src/ui/LintFixture.tsx";
const THEME = "src/theme/lintFixture.ts";
const rule = (id: string, source: string, file = FEATURE) => lint(source, file).filter((m) => m.ruleId === id);

describe("design-tokens/no-raw-radius", () => {
  it("reports an off-scale radius with its line and the token to use", () => {
    const hits = rule("design-tokens/no-raw-radius", `export const a = 1;\nexport const s = { borderRadius: 7 };`);
    expect(hits).toHaveLength(1);
    expect(hits[0]!.line).toBe(2);
    expect(hits[0]!.message).toMatch(/shape\./);
  });
  it("reports a corner radius key too", () => {
    expect(rule("design-tokens/no-raw-radius", `export const s = { borderTopStartRadius: 3 };`)).toHaveLength(1);
  });
  it("allows tokens, 0 and a scale value", () => {
    const src = `import { shape } from "../../theme/tokens.generated"; export const s = { borderRadius: shape.medium, borderTopStartRadius: 0 };`;
    expect(rule("design-tokens/no-raw-radius", src)).toEqual([]);
  });
});

describe("design-tokens/no-raw-spacing", () => {
  it.each(["padding: 7", "marginTop: 13", "gap: 3", "paddingHorizontal: 12", "rowGap: 9", "inset: 4"])("reports %s", (decl) => {
    expect(rule("design-tokens/no-raw-spacing", `export const s = { ${decl} };`)).toHaveLength(1);
  });
  it("allows tokens, 0, auto and scale steps", () => {
    const src = `export const s = { padding: spacing.md, margin: 0, marginStart: "auto", gap: 10 };`;
    expect(rule("design-tokens/no-raw-spacing", src)).toEqual([]);
  });
  it("does not touch unrelated numeric keys", () => {
    expect(rule("design-tokens/no-raw-spacing", `export const s = { width: 7, opacity: 3 };`)).toEqual([]);
  });
});

describe("design-tokens/no-raw-type", () => {
  it.each(["fontSize: 13", "lineHeight: 18", "letterSpacing: 0.5", "fontWeight: \"600\"", "fontFamily: \"Inter\""])("reports %s", (decl) => {
    expect(rule("design-tokens/no-raw-type", `export const s = { ${decl} };`)).toHaveLength(1);
  });
  it("is allowed in the theme and the kit's text primitive", () => {
    expect(rule("design-tokens/no-raw-type", `export const s = { fontSize: 13 };`, THEME)).toEqual([]);
    expect(rule("design-tokens/no-raw-type", `export const s = { fontSize: 13 };`, "src/ui/AppText.tsx")).toEqual([]);
    expect(rule("design-tokens/no-raw-type", `export const s = { fontFamily: "Inter" };`, "src/platform/fonts.ts")).toEqual([]);
  });
});

describe("raw colours and Paper imports", () => {
  it("a raw colour outside the theme still fails", () => {
    const hits = lint(`export const s = { color: "#ff0000" };`, FEATURE).filter((m) => m.ruleId === "no-restricted-syntax");
    expect(hits).toHaveLength(1);
  });
  it.each(["Button", "Dialog", "Menu", "Searchbar"])("Paper %s outside the kit fails", (name) => {
    const src = `import { ${name} } from "react-native-paper"; export const A = ${name};`;
    expect(rule("no-restricted-imports", src)).toHaveLength(1);
  });
  it("Paper Button inside the kit and non-restricted Paper imports pass", () => {
    expect(rule("no-restricted-imports", `import { Button } from "react-native-paper"; export const A = Button;`, KIT)).toEqual([]);
    expect(rule("no-restricted-imports", `import { Divider } from "react-native-paper"; export const A = Divider;`)).toEqual([]);
  });
});

describe("suppression baseline", () => {
  const file = path.join(client, "eslint-suppressions.json");
  // The M4 total. A change that adds violations fails lint; this fails a change that raises the baseline.
  const M4_TOTAL = 265;
  it("never exceeds the M4 total (M5 shrinks it, M6 deletes it)", () => {
    if (!fs.existsSync(file)) return; // deleted at M6
    const data = JSON.parse(fs.readFileSync(file, "utf8")) as Record<string, Record<string, { count: number }>>;
    const total = Object.values(data).flatMap((r) => Object.values(r)).reduce((n, r) => n + r.count, 0);
    expect(total).toBeLessThanOrEqual(M4_TOTAL);
  });
});
