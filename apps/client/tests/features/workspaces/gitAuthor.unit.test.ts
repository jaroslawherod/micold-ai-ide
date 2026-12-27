// #2261 T002 (FR-003, FR-004): the git author form's validation, a mirror of `GitIdentity::new`.
import { validateGitAuthor } from "../../../src/features/workspaces/gitAuthor";

const P = "settings.orchestratorProjects.git.";

describe("validateGitAuthor", () => {
  it("treats two empty fields as a clear", () => {
    expect(validateGitAuthor("", "")).toEqual({ ok: true, author: null });
    expect(validateGitAuthor("  ", "\t ")).toEqual({ ok: true, author: null });
  });

  it("requires a name when the email is filled", () => {
    expect(validateGitAuthor("  ", "a@b.c")).toEqual({ ok: false, field: "name", message: `${P}nameRequired` });
  });

  it("refuses control characters in the name", () => {
    expect(validateGitAuthor("Ada\u0007", "a@b.c")).toEqual({ ok: false, field: "name", message: `${P}nameInvalid` });
    expect(validateGitAuthor("Ada\u0085", "a@b.c")).toEqual({ ok: false, field: "name", message: `${P}nameInvalid` });
    expect(validateGitAuthor("Ada\u007f", "a@b.c")).toEqual({ ok: false, field: "name", message: `${P}nameInvalid` });
  });

  it("requires an email when the name is filled", () => {
    expect(validateGitAuthor("Ada", " ")).toEqual({ ok: false, field: "email", message: `${P}emailRequired` });
  });

  it.each(["ada", "@example.org", "ada@", "a da@example.org", "ada@exa mple.org", "ada@example.org\u0001"])("refuses the email %j", (email) => {
    expect(validateGitAuthor("Ada", email)).toEqual({ ok: false, field: "email", message: `${P}emailInvalid` });
  });

  it("trims both fields", () => {
    expect(validateGitAuthor("  Ada Lovelace ", " ada@example.org  ")).toEqual({ ok: true, author: { name: "Ada Lovelace", email: "ada@example.org" } });
  });

  it("checks the name before the email", () => {
    expect(validateGitAuthor("", "")).toMatchObject({ ok: true });
    expect(validateGitAuthor("Ada\u0007", "bad")).toMatchObject({ field: "name", message: `${P}nameInvalid` });
    expect(validateGitAuthor("", "bad")).toMatchObject({ field: "name", message: `${P}nameRequired` });
  });
});
