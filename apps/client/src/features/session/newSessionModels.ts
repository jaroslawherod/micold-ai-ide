// The model options of the New session dialog (#1737): Default, the provider's shortcuts and "Other model…".
// The agent's own list is not known before the session runs, so the dialog offers the provider's fallback.
import { shortcutModels } from "@micold/protocol";
import type { Translator } from "../../i18n/translator";
import { formatModelId } from "../transcript/modelName";

export const DEFAULT_MODEL = "default";
/** The menu value of "Other model…"; no model name can equal it (it starts with `-`). */
export const OTHER_MODEL = "-other";

const SHORTCUT_LABEL = { sonnet: "model.sonnet", opus: "model.opus", haiku: "model.haiku" } as const;

export function newSessionModels(provider: string, current: string, t: Translator["t"]): { value: string; label: string }[] {
  const label = (v: string) => (v === DEFAULT_MODEL ? t("model.default") : v in SHORTCUT_LABEL ? t(SHORTCUT_LABEL[v as keyof typeof SHORTCUT_LABEL]) : formatModelId(v));
  const values = [DEFAULT_MODEL, ...shortcutModels(provider)];
  if (!values.includes(current)) values.push(current);
  return [...values.map((v) => ({ value: v, label: label(v) })), { value: OTHER_MODEL, label: t("model.other") }];
}
