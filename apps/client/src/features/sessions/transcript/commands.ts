// The commands fallback of the composer (#2061 M6b T231): the slash commands Claude Code always has,
// offered while a draft is `/name`. The web has no session command list on the wire, so this is the
// only list. It mirrors `micold-core` `BUILT_INS` and `TERMINAL_ONLY` (structured/commands); the
// app's own commands (`model`, `effort`, `shortcuts`) are left out of the list, see plan.md *M6b design*.
// The composer handles `/model` and `/effort` itself (#2333).
import type { MessageId } from "../../../i18n/catalog";

export interface SlashCommand {
  /** Without the slash. */
  name: string;
  /** Other names Claude Code accepts for it. */
  aliases?: readonly string[];
  /** Present for a command that needs Claude Code's terminal: why, as a message id. */
  terminalOnly?: MessageId;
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

const answersTo = (c: SlashCommand, name: string) => c.name === name || (c.aliases?.includes(name) ?? false);

/** The rows whose name or alias starts with `query`, any case, in the list's order. */
export function narrow(query: string): SlashCommand[] {
  const q = query.toLowerCase();
  return FALLBACK_COMMANDS.filter((c) => [c.name, ...(c.aliases ?? [])].some((n) => n.startsWith(q)));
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

/** The terminal-only command a draft is, by name or alias (`/login now` too), or null. */
export function terminalOnlyOf(draft: string): SlashCommand | null {
  const m = /^\/([^\s/]+)(?:\s|$)/.exec(draft);
  if (!m) return null;
  const name = m[1]!.toLowerCase();
  return FALLBACK_COMMANDS.find((c) => c.terminalOnly && answersTo(c, name)) ?? null;
}
