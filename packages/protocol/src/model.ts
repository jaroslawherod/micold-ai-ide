import type { ReportedModel } from "./api";

/** The model names each provider's CLI accepts as shortcuts, offered when the agent reported no list (#1737).
 * A provider with no entry has none, so the picker offers Default and the typed name only. */
const SHORTCUT_MODELS: Readonly<Record<string, readonly string[]>> = {
  claude_code: ["sonnet", "opus", "haiku"],
};

/** The shortcut models of `provider` (default: Claude Code's). */
export function shortcutModels(provider: string = "claude_code"): readonly string[] {
  return SHORTCUT_MODELS[provider] ?? [];
}

/** The model values to offer, Default first: the agent's reported list when it sent one, else the provider's
 * shortcuts; the session's current choice is added when the list lacks it (a name typed or set elsewhere). */
export function modelValues(reported: readonly ReportedModel[] | undefined, provider: string | undefined, current: string): string[] {
  const listed = reported?.length ? reported.map((m) => m.value) : ["default", ...shortcutModels(provider)];
  const withDefault = listed.includes("default") ? listed : ["default", ...listed];
  return withDefault.includes(current) ? withDefault : [...withDefault, current];
}

/** The longest model name the daemon accepts, in bytes (micold_core::structured::model::MAX_MODEL_NAME_BYTES). */
export const MAX_MODEL_NAME_BYTES = 128;

export type ModelNameProblem = "blank" | "whitespace" | "flag" | "too_long";

/** Why `name` is not a model name the daemon accepts, or null when it is: it is checked before anything is sent. */
export function validateModelName(name: string): ModelNameProblem | null {
  if (name.trim() === "") return "blank";
  if (/\s/u.test(name)) return "whitespace";
  if (name.startsWith("-")) return "flag";
  if (new TextEncoder().encode(name).length > MAX_MODEL_NAME_BYTES) return "too_long";
  return null;
}
