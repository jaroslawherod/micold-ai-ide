/**
 * @jest-environment node
 */
// 2381 T067 (SC-004): Paper's Dialog, Menu, Button, TextInput and Searchbar are the kit's to wrap. The
// lint's baseline (eslint-suppressions.json) hides an existing import; this list does not.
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
  // The composer's large editor belongs to the composer area, which moves it.
  it("has no Dialog but the large editor's", () => {
    expect(importers("Dialog")).toEqual([path.join("features", "sessions", "transcript", "LargeEditor.tsx")]);
  });
  it.each(["Menu", "Searchbar"])("has no %s", (name) => {
    expect(importers(name)).toEqual([]);
  });
});
