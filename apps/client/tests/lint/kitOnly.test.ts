/**
 * @jest-environment node
 */
// 2381 T067, T072 (SC-004): the Paper components the kit wraps are imported by the kit alone. The lint
// says so line by line; this also catches an `eslint-disable` comment.
import fs from "fs";
import path from "path";

const src = path.resolve(__dirname, "../../src");
const files = (fs.readdirSync(src, { recursive: true }) as string[]).filter((f) => /\.tsx?$/.test(f) && !f.startsWith(`ui${path.sep}`));

/** The files outside the kit that import `name` from Paper. */
function importers(name: string): string[] {
  return files.filter((f) => {
    const source = fs.readFileSync(path.join(src, f), "utf8");
    return [...source.matchAll(/import\s*\{([^}]*)\}\s*from\s*"react-native-paper"/g)].some((m) =>
      m[1]!.split(",").some((part) => part.trim().split(/\s+as\s+/)[0] === name),
    );
  });
}

describe("Paper outside the kit", () => {
  it("finds an import that is there", () => {
    expect(importers("useTheme").length).toBeGreaterThan(0);
  });
  it.each(["Button", "TextInput", "Dialog", "Menu", "Searchbar", "Text", "Surface", "Card"])("has no %s", (name) => {
    expect(importers(name)).toEqual([]);
  });
});
