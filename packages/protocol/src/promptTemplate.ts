// The default prompt template's syntax (feature 1161, `micold_core::sessions::prompt_template`): `{name}`
// names one of PROMPT_PLACEHOLDERS, `{{` and `}}` are literal braces, any other brace is an error.
// The orchestrator decides whether a template is saved; this scan lets the client name what it
// refused, and lets the mock answer as the daemon does.

/** The placeholder spellings, in the order `PromptTemplate::PLACEHOLDERS` lists them. */
export const PROMPT_PLACEHOLDERS = ["issue", "issue_title", "issue_body", "branch", "type", "name"] as const;
export type PromptPlaceholder = (typeof PROMPT_PLACEHOLDERS)[number];

/** A parsed template, or why it does not parse: the first unknown `{name}`, or a lone brace. */
export type ParsedPromptTemplate =
  | { ok: true; segments: ReadonlyArray<string | { placeholder: PromptPlaceholder }> }
  | { ok: false; problem: { kind: "unknown"; name: string } | { kind: "unbalanced" } };

const isPlaceholder = (name: string): name is PromptPlaceholder => (PROMPT_PLACEHOLDERS as readonly string[]).includes(name);

/** One left-to-right scan, as `PromptTemplate::parse`. */
export function parsePromptTemplate(text: string): ParsedPromptTemplate {
  const segments: Array<string | { placeholder: PromptPlaceholder }> = [];
  for (const [token, name] of text.matchAll(/\{\{|\}\}|\{([^{}]*)\}|[{}]|[^{}]+/g)) {
    if (token === "{{" || token === "}}") segments.push(token.charAt(0));
    else if (name !== undefined) {
      if (!isPlaceholder(name)) return { ok: false, problem: { kind: "unknown", name } };
      segments.push({ placeholder: name });
    } else if (token === "{" || token === "}") return { ok: false, problem: { kind: "unbalanced" } };
    else segments.push(token);
  }
  return { ok: true, segments };
}
