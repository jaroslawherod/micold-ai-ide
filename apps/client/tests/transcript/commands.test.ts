// #2061 T231: the commands fallback list and the slash query over a draft. #2351 T019: the menu's rows
// from a session's own list, and `narrow`/`terminalOnlyOf` over whichever rows the menu shows.
import type { SessionCommand } from "@micold/protocol";
import { FALLBACK_COMMANDS, menuCommands, narrow, paletteQuery, terminalOnlyOf } from "../../src/features/transcript/commands";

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

describe("narrow over the fixed list", () => {
  it("keeps the rows whose name starts with the query, any case, in the list's order", () => {
    expect(narrow(FALLBACK_COMMANDS, "").map((c) => c.name)).toEqual(FALLBACK_COMMANDS.map((c) => c.name));
    expect(narrow(FALLBACK_COMMANDS, "CO").map((c) => c.name)).toEqual(["compact", "context", "config"]);
    expect(narrow(FALLBACK_COMMANDS, "zzz")).toEqual([]);
  });
  it("matches a terminal-only command by its alias", () => {
    expect(narrow(FALLBACK_COMMANDS, "sett").map((c) => c.name)).toEqual(["config"]);
  });
});

describe("terminalOnlyOf over the fixed list", () => {
  it("names a terminal-only command in a draft, by name or alias, with or without arguments", () => {
    expect(terminalOnlyOf(FALLBACK_COMMANDS, "/login")?.name).toBe("login");
    expect(terminalOnlyOf(FALLBACK_COMMANDS, "/settings now")?.name).toBe("config");
    expect(terminalOnlyOf(FALLBACK_COMMANDS, "/LOGOUT")?.name).toBe("logout");
  });
  it("is null for a built-in, an unknown command and plain text", () => {
    for (const text of ["/compact", "/nonesuch", "login", "say /login", "/"]) expect(terminalOnlyOf(FALLBACK_COMMANDS, text)).toBeNull();
  });
});

describe("the fallback list", () => {
  it("holds the built-ins, then the terminal-only commands with a reason each", () => {
    expect(FALLBACK_COMMANDS.filter((c) => !c.terminalOnly).map((c) => c.name)).toEqual(["clear", "compact", "context", "init", "usage"]);
    expect(FALLBACK_COMMANDS.filter((c) => c.terminalOnly).map((c) => c.name)).toEqual(["config", "mcp", "agents", "login", "logout"]);
  });
});

const session: SessionCommand[] = [
  { name: "compact", kind: "built_in", description: "Summarize" },
  { name: "review", kind: "custom", description: "The checklist" },
  { name: "model", kind: "app" },
  { name: "orchestrator-bot", kind: "skill", description: "Organize work" },
  { name: "doctor", kind: "built_in", terminal_only: "cli" },
  { name: "config", kind: "built_in", aliases: ["settings"], terminal_only: "config", description: null },
  { name: "review", kind: "skill" },
  { name: "speckit-autopilot", kind: "skill", description: "Run it end to end" },
];

describe("menuCommands", () => {
  it("is the fixed list unchanged, in order and with no kind or description, while the session reported none (US2-1, SC-002)", () => {
    const rows = menuCommands(null);
    expect(rows).toEqual(FALLBACK_COMMANDS);
    for (const r of rows) expect(r).not.toHaveProperty("kind");
    for (const r of rows) expect(r).not.toHaveProperty("description");
  });
  it("leaves out app commands (FR-004)", () => {
    expect(menuCommands(session).map((c) => c.name)).not.toContain("model");
  });
  it("orders skills, then custom, then built-in commands, alphabetical within each (FR-008)", () => {
    expect(menuCommands(session).map((c) => `${c.kind}:${c.name}`)).toEqual([
      "skill:orchestrator-bot",
      "skill:review",
      "skill:speckit-autopilot",
      "custom:review",
      "built_in:compact",
      "built_in:config",
      "built_in:doctor",
    ]);
  });
  it("keeps the description and aliases, and words a terminal-only reason as a message id, `cli` included", () => {
    const rows = menuCommands(session);
    expect(rows.find((c) => c.name === "speckit-autopilot")?.description).toBe("Run it end to end");
    expect(rows.find((c) => c.name === "config")).toEqual({ name: "config", kind: "built_in", aliases: ["settings"], terminalOnly: "commands.why.config" });
    expect(rows.find((c) => c.name === "doctor")?.terminalOnly).toBe("commands.why.cli");
    expect(rows.find((c) => c.name === "compact")?.terminalOnly).toBeUndefined();
  });
  it("keeps both `review` rows with their kinds (US1-6)", () => {
    expect(narrow(menuCommands(session), "rev").map((c) => c.kind)).toEqual(["skill", "custom"]);
  });
  it("sorts names ignoring case (FR-008)", () => {
    const list = [{ name: "Zeta", kind: "custom" }, { name: "alpha", kind: "custom" }] as SessionCommand[];
    expect(menuCommands(list).map((c) => c.name)).toEqual(["alpha", "Zeta"]);
  });
  it("keeps one row, the first, for a kind and name reported twice (a user and a project command)", () => {
    const list = [
      { name: "review", kind: "custom", description: "user" },
      { name: "review", kind: "custom", description: "project" },
      { name: "zeta", kind: "custom" },
    ] as SessionCommand[];
    expect(menuCommands(list).map((c) => `${c.name}:${c.description ?? ""}`)).toEqual(["review:user", "zeta:"]);
  });
});

describe("narrow and terminalOnlyOf over a session's rows", () => {
  const rows = menuCommands(session);
  it("narrows by name or alias prefix, any case, keeping the rows' order (FR-007, FR-008)", () => {
    expect(narrow(rows, "SPE").map((c) => c.name)).toEqual(["speckit-autopilot"]);
    expect(narrow(rows, "co").map((c) => c.name)).toEqual(["compact", "config"]);
    expect(narrow(rows, "sett").map((c) => c.name)).toEqual(["config"]);
    expect(narrow(rows, "zzz")).toEqual([]);
  });
  it("finds a terminal-only row by name, by alias and for a command Claude Code marks itself (FR-010)", () => {
    expect(terminalOnlyOf(rows, "/config")?.name).toBe("config");
    expect(terminalOnlyOf(rows, "/settings x")?.name).toBe("config");
    expect(terminalOnlyOf(rows, "/doctor")?.terminalOnly).toBe("commands.why.cli");
    expect(terminalOnlyOf(rows, "/speckit-autopilot #2351")).toBeNull();
    expect(terminalOnlyOf(rows, "/login")).toBeNull();
  });
});
