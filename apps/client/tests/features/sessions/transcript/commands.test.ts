// #2061 T231: the commands fallback list and the slash query over a draft.
import type { SessionCommand } from "@micold/protocol";
import { appCommandOf, FALLBACK_COMMANDS, menuCommands, narrow as narrowRows, paletteQuery, terminalOnlyOf as terminalOf } from "../../../../src/features/sessions/transcript/commands";

const narrow = (q: string) => narrowRows(FALLBACK_COMMANDS, q);
const terminalOnlyOf = (draft: string) => terminalOf(FALLBACK_COMMANDS, draft);

describe("paletteQuery", () => {
  it("is the name typed after a leading slash, while the draft is only that", () => {
    expect(paletteQuery("/")).toBe("");
    expect(paletteQuery("/co")).toBe("co");
    expect(paletteQuery("/Compact")).toBe("Compact");
  });
  it("is null once there is a space, a line break, other text or no slash", () => {
    for (const text of ["", "co", "/compact now", "/compact\n", "hello /co", " /co", "//"]) expect(paletteQuery(text)).toBeNull();
  });
});

describe("narrow", () => {
  it("keeps the rows whose name starts with the query, any case, in the list's order", () => {
    expect(narrow("").map((c) => c.name)).toEqual(FALLBACK_COMMANDS.map((c) => c.name));
    expect(narrow("CO").map((c) => c.name)).toEqual(["compact", "context", "config"]);
    expect(narrow("zzz")).toEqual([]);
  });
  it("matches a terminal-only command by its alias", () => {
    expect(narrow("sett").map((c) => c.name)).toEqual(["config"]);
  });
});

describe("terminalOnlyOf", () => {
  it("names a terminal-only command in a draft, by name or alias, with or without arguments", () => {
    expect(terminalOnlyOf("/login")?.name).toBe("login");
    expect(terminalOnlyOf("/settings now")?.name).toBe("config");
    expect(terminalOnlyOf("/LOGOUT")?.name).toBe("logout");
  });
  it("is null for a built-in, an unknown command and plain text", () => {
    for (const text of ["/compact", "/nonesuch", "login", "say /login", "/"]) expect(terminalOnlyOf(text)).toBeNull();
  });
});

describe("the fallback list", () => {
  it("holds the built-ins, then the terminal-only commands with a reason each", () => {
    expect(FALLBACK_COMMANDS.filter((c) => !c.terminalOnly).map((c) => c.name)).toEqual(["clear", "compact", "context", "init", "usage"]);
    expect(FALLBACK_COMMANDS.filter((c) => c.terminalOnly).map((c) => c.name)).toEqual(["config", "mcp", "agents", "login", "logout"]);
  });
});

describe("appCommandOf", () => {
  it("is /model or /effort with the rest of the draft, trimmed, as its argument", () => {
    expect(appCommandOf("/model")).toEqual({ name: "model", arg: "" });
    expect(appCommandOf("/effort   \n")).toEqual({ name: "effort", arg: "" });
    expect(appCommandOf("/model  opus ")).toEqual({ name: "model", arg: "opus" });
    expect(appCommandOf("/effort high on")).toEqual({ name: "effort", arg: "high on" });
  });
  it("is null for another command, another case, or a draft that does not start with the slash", () => {
    for (const text of ["/models", "/Model", "/compact", " /model", "say /effort", "model"]) expect(appCommandOf(text)).toBeNull();
  });
});

describe("menuCommands (#2351)", () => {
  const list: SessionCommand[] = [
    { name: "compact", kind: "built_in" },
    { name: "review", kind: "custom", argument_hint: "<pr>" },
    { name: "Zed", kind: "skill" },
    { name: "review", kind: "skill", description: "Review the diff" },
    { name: "review", kind: "skill", description: "Another one" },
    { name: "alpha", kind: "skill" },
    { name: "doctor", kind: "built_in", terminal_only: "cli" },
    { name: "config", kind: "built_in", aliases: ["settings"], terminal_only: "config" },
    { name: "model", kind: "app" },
  ];
  const rows = menuCommands(list);

  it("is the fixed list, unchanged, while the session has reported none", () => {
    expect(menuCommands(null)).toBe(FALLBACK_COMMANDS);
  });
  it("groups skills, custom and built-ins, alphabetical in each, without app commands or repeats", () => {
    expect(rows.map((c) => `${c.kind}:${c.name}`)).toEqual(["skill:alpha", "skill:review", "skill:Zed", "custom:review", "built_in:compact", "built_in:config", "built_in:doctor"]);
    expect(rows[1]!.description).toBe("Review the diff");
  });
  it("narrows by name or alias in any case, and refuses the terminal's commands", () => {
    expect(narrowRows(rows, "z").map((c) => c.name)).toEqual(["Zed"]);
    expect(narrowRows(rows, "SETT").map((c) => c.name)).toEqual(["config"]);
    expect(terminalOf(rows, "/doctor now")?.terminalOnly).toBe("commands.why.cli");
    expect(terminalOf(rows, "/settings")?.terminalOnly).toBe("commands.why.config");
    expect(terminalOf(rows, "/review")).toBeNull();
  });
});
