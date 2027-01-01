// The slash commands of the composer's `/` menu. A session's own list (#2351), as Claude Code reports it:
// skills, then custom commands, then built-ins, the app's own commands (`model`, `effort`, `shortcuts`)
// left out. Until the session has reported one, the fixed list (#2061 M6b T231) of the commands Claude
// Code always has, which mirrors `micold-core` `BUILT_INS` and `TERMINAL_ONLY` (structured/commands).
// The composer handles `/model` and `/effort` itself (#2333).
import type { SessionCommand } from "@micold/protocol";
import type { MessageId } from "../../../i18n/catalog";

export interface SlashCommand {
  /** Without the slash. */
  name: string;
  /** Other names Claude Code accepts for it. */
  aliases?: readonly string[];
  /** Present for a command that needs Claude Code's terminal: why, as a message id. */
  terminalOnly?: MessageId;
  /** A session row's kind; absent on a fixed-list row. */
  kind?: "skill" | "custom" | "built_in";
  /** What it does, when the session says. */
  description?: string;
}

export const FALLBACK_COMMANDS: readonly SlashCommand[] = [
  { name: "clear" },
  { name: "compact" },
  { name: "context" },
  { name: "init" },
  { name: "usage" },
  { name: "config", aliases: ["settings"], terminalOnly: "commands.why.config" },
  { name: "mcp", terminalOnly: "commands.why.mcp" },
  { name: "agents", terminalOnly: "commands.why.agents" },
  { name: "login", terminalOnly: "commands.why.login" },
  { name: "logout", terminalOnly: "commands.why.logout" },
];

/** The name typed after the slash while the draft is only that: no space, no line break, nothing before. */
export function paletteQuery(draft: string): string | null {
  const m = /^\/([^\s/]*)$/.exec(draft);
  return m ? m[1]! : null;
}

/** A row's identity in the menu: a session may report a skill and a custom command of one name. */
export const commandKey = (c: SlashCommand) => `${c.kind ?? "fixed"}:${c.name}`;

const answersTo = (c: SlashCommand, name: string) => [c.name, ...(c.aliases ?? [])].some((n) => n.toLowerCase() === name);

const GROUP = { skill: 0, custom: 1, built_in: 2 } as const;

const byGroupThenName = (a: SlashCommand, b: SlashCommand) =>
  GROUP[a.kind!] - GROUP[b.kind!] || a.name.localeCompare(b.name, "en", { sensitivity: "base" });

/** The menu's rows for a session's list: app commands left out, grouped skill, custom, built-in and
 * alphabetical within each (FR-004, FR-008); the fixed list while the session has reported none. A kind
 * and name reported twice (a user and a project `review`) is one row, the first. */
export function menuCommands(list: readonly SessionCommand[] | null): readonly SlashCommand[] {
  if (list === null) return FALLBACK_COMMANDS;
  const rows = new Map<string, SlashCommand>();
  for (const c of list) {
    if (c.kind === "app") continue;
    const row: SlashCommand = {
      name: c.name,
      kind: c.kind,
      ...(c.aliases?.length ? { aliases: c.aliases } : {}),
      ...(c.description ? { description: c.description } : {}),
      ...(c.terminal_only ? { terminalOnly: `commands.why.${c.terminal_only}` as const } : {}),
    };
    if (!rows.has(commandKey(row))) rows.set(commandKey(row), row);
  }
  return [...rows.values()].sort(byGroupThenName);
}

/** The rows whose name or alias starts with `query`, any case, in the rows' order. */
export function narrow(rows: readonly SlashCommand[], query: string): SlashCommand[] {
  const q = query.toLowerCase();
  return rows.filter((c) => [c.name, ...(c.aliases ?? [])].some((n) => n.toLowerCase().startsWith(q)));
}

/** A command the composer handles itself and never sends; `arg` is empty when there is none (#2333). */
export interface AppCommand {
  name: "model" | "effort";
  arg: string;
}

/** The app command a draft is, or null. Read as `micold-core` `classify_draft` does: the name as written. */
export function appCommandOf(draft: string): AppCommand | null {
  const m = /^\/(model|effort)(?:\s+([\s\S]*))?$/.exec(draft);
  return m ? { name: m[1] as AppCommand["name"], arg: (m[2] ?? "").trim() } : null;
}

/** The terminal-only row a draft is, by name or alias (`/login now` too), or null. */
export function terminalOnlyOf(rows: readonly SlashCommand[], draft: string): SlashCommand | null {
  const m = /^\/([^\s/]+)(?:\s|$)/.exec(draft);
  if (!m) return null;
  const name = m[1]!.toLowerCase();
  return rows.find((c) => c.terminalOnly && answersTo(c, name)) ?? null;
}
