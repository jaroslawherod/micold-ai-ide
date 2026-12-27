// The model and effort values the session chips and the coordinator's pickers offer (#2344, #1737, #2811),
// and what each is called. One list for both.
import type { Translator } from "../../../i18n/translator";
import type { MessageId } from "../../../i18n/catalog";
import { formatModelId } from "./modelName";

/** Claude Code's levels, least to most (micold_core::sessions::structured::effort::EFFORT_LEVELS). */
export const EFFORT_LEVELS = ["low", "medium", "high", "xhigh", "max"] as const;

export const DEFAULT_EFFORT = "default";
export const DEFAULT_MODEL = "default";

const EFFORT_LABEL: Record<(typeof EFFORT_LEVELS)[number] | typeof DEFAULT_EFFORT, MessageId> = {
  default: "effort.default",
  low: "effort.low",
  medium: "effort.medium",
  high: "effort.high",
  xhigh: "effort.xhigh",
  max: "effort.max",
};

const MODEL_LABEL: Record<string, MessageId> = {
  default: "model.default",
  sonnet: "model.sonnet",
  opus: "model.opus",
  haiku: "model.haiku",
};

type Translate = Translator["t"];

/** A level a later CLI reports, outside the known list, is shown by its own name. */
export const effortLabel = (t: Translate, value: string): string =>
  Object.hasOwn(EFFORT_LABEL, value) ? t(EFFORT_LABEL[value as keyof typeof EFFORT_LABEL]) : value;

/** The version is parsed from the id; an id of another shape is shown as it is. */
export const modelLabel = (t: Translate, value: string): string =>
  Object.hasOwn(MODEL_LABEL, value) ? t(MODEL_LABEL[value]!) : formatModelId(value);

/** "Default", naming the model that Settings has for it, `named`, when there is one (#2992 FR-013). */
export const defaultLabel = (t: Translate, named: string | null | undefined): string =>
  named ? t("model.defaultNamed", { model: modelLabel(t, named) }) : t("model.default");

/** A choice of a model for a session that is not started yet: `null` is Default, which Settings may name. */
export const choiceLabel = (t: Translate, model: string | null | undefined, named: string | null | undefined): string =>
  model && model !== DEFAULT_MODEL ? modelLabel(t, model) : defaultLabel(t, named);
