// The words of a task's steps (#3061, plan 7): each state and reason in the user's language. A worker's own reason and
// what a project's files say stay as they are, as text. Each takes the caller's translator: a dialog renders in a
// portal, outside the intl provider.
import React from "react";
import type { LeftOut, StepState, StepView } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";
import type { Translator } from "../../i18n/translator";
import { AppSpan } from "../../ui";
import type { PillTone } from "../../ui/AppPill";

/** How often a step may fail before the coordinator is asked (`MOST_ATTEMPTS` of the flow program). */
export const MOST_ATTEMPTS = 3;

export const shortCommit = (commit: string): string => commit.slice(0, 7);

export const STEP_STATE: Record<StepState["kind"], { text: MessageId; tone: PillTone; icon: string }> = {
  passed: { text: "board.steps.state.passed", tone: "success", icon: "check-circle-outline" },
  failed: { text: "board.steps.state.failed", tone: "error", icon: "close-circle-outline" },
  stopped: { text: "board.steps.state.stopped", tone: "warning", icon: "pause-circle-outline" },
  under_way: { text: "board.steps.state.underWay", tone: "neutral", icon: "progress-clock" },
  not_reached: { text: "board.steps.state.notReached", tone: "neutral", icon: "circle-outline" },
  did_not_apply: { text: "board.steps.state.didNotApply", tone: "neutral", icon: "minus-circle-outline" },
  left_out: { text: "board.steps.state.leftOut", tone: "neutral", icon: "minus-circle-outline" },
};

export const LEFT_OUT_KEY: Record<LeftOut, MessageId> = {
  fast_path: "board.steps.leftOut.fastPath",
  red: "board.steps.leftOut.red",
  changes: "board.steps.leftOut.changes",
  conflict: "board.steps.leftOut.conflict",
  passed_by: "board.steps.leftOut.passedBy",
  other_flow: "board.steps.leftOut.otherFlow",
  no_flow_yet: "board.steps.leftOut.noFlowYet",
};

const WHY_KEY: Record<string, MessageId> = {
  exit: "board.steps.why.exit",
  could_not_run: "board.steps.why.couldNotRun",
  time_limit: "board.steps.why.timeLimit",
  cut_off: "board.steps.why.cutOff",
  changes: "board.steps.why.changes",
  review_changed: "board.steps.why.reviewChanged",
  commit_changed: "board.steps.why.commitChanged",
  labels: "board.steps.why.labels",
  paths: "board.steps.why.paths",
  flow: "board.steps.why.flow",
  replaced: "board.steps.why.replaced",
  unchanged: "board.steps.why.unchanged",
};

/** Why a step ended as it did: by its code, else in the words of the worker. */
export type Why = Partial<Pick<StepView, "code" | "value" | "reason" | "cut">>;

export function whyText(t: Translator["t"], { code, value, reason, cut }: Why, nameOf = (step: string) => step): string | null {
  const whole = (text: string) => (cut ? t("board.steps.cut", { text }) : text);
  const key = code ? WHY_KEY[code] : undefined;
  if (!key) return reason ? whole(reason) : null;
  const said = value ?? "";
  if (code === "could_not_run" && said.startsWith("-")) return t("board.steps.why.signal", { value: said.slice(1) });
  if (code === "replaced") return t(key, { value: nameOf(said) });
  // Only a condition of the project's files can be long enough to be cut.
  return t(key, { value: cut ? whole(said) : said });
}

/** Stands for the commit in a text, so that it can be told from the words around it. */
const HERE = "\u0001";

/** A text whose value `name` is set as code. */
export function WithCode({ t, id, name, code, values }: { t: Translator["t"]; id: MessageId; name: string; code: string; values?: Record<string, string> }) {
  const [before, after = ""] = t(id, { ...values, [name]: HERE }).split(HERE);
  return (
    <>
      {before}
      <AppSpan code>{code}</AppSpan>
      {after}
    </>
  );
}

/** The text `id` with its `{commit}` in the code font, and its other `values` filled in; for inside an `AppText`. */
export function WithCommit({ t, id, commit, values }: { t: Translator["t"]; id: MessageId; commit: string; values?: Record<string, string> }) {
  return <WithCode t={t} id={id} name="commit" code={shortCommit(commit)} values={values} />;
}
