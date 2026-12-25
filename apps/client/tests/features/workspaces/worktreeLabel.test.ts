// 2198 M1 (FR-001, FR-011): the project's default worktree reads "default worktree" in both languages.
import { createTranslator } from "../../../src/i18n/translator";
import { locationTitle } from "../../../src/features/workspaces/worktreeLabel";

const loc = (isDefault: boolean) => ({ name: "main", isDefault });

it("names the default worktree by the shared label, in English and Polish", () => {
  expect(locationTitle(loc(true), createTranslator("en").t)).toBe("default worktree");
  expect(locationTitle(loc(true), createTranslator("pl").t)).toBe("domyślny worktree");
});

it("names any other worktree by its own name", () => {
  expect(locationTitle(loc(false), createTranslator("en").t)).toBe("main");
});
