// A coordinator's proposal and the settings of a project's workers, in the user's words (#2996 M9, FR-009,
// FR-031, FR-034): what a setting, a value, an outcome and a piece of evidence is called. The server's option
// strings and subject are never shown.
import type { Cited, ProposalOutcome, QuestionRow, RevertOutcome, WorkerProposal } from "@micold/protocol";
import type { Translator } from "../../i18n/translator";
import type { MessageId } from "../../i18n/catalog";
import { effortLabel, modelLabel } from "../sessions/transcript/sessionChoices";

type T = Translator["t"];

const SETTINGS: Readonly<Record<string, MessageId>> = {
  memory: "workerTuning.setting.memory",
  cpu: "workerTuning.setting.cpu",
  model: "workerTuning.setting.model",
  effort: "workerTuning.setting.effort",
};

/** The name of `setting`; one that this client does not know has its own. */
export const settingName = (t: T, setting: string): string => (SETTINGS[setting] ? t(SETTINGS[setting]) : setting);

const isSize = (setting: string) => setting === "memory" || setting === "cpu";

/** `quantity` in words, such as `4 GiB` or `0.5 CPUs`; `undefined` when it is none. */
export function sizeText(t: T, quantity: string): string | undefined {
  const [, number, unit] = /^(\d+(?:\.\d+)?)(m|[KMGT]i)?$/.exec(quantity) ?? [];
  if (number === undefined) return undefined;
  const count = Number(number);
  if (unit === undefined || unit === "m") return t("workerTuning.value.cpu", { count: unit ? count / 1000 : count });
  return t("workerTuning.value.memory", { count, unit: `${unit}B` });
}

/** `value` of `setting` in words; an absent one and `default` are what holds without a value of the project. */
export function valueText(t: T, setting: string, value: string | null | undefined): string {
  if (value === null || value === undefined || value === "default") return t(isSize(setting) ? "workerTuning.value.template" : "workerTuning.value.cli");
  if (value === "unknown") return t("workerTuning.value.unknown");
  if (value === "unavailable") return t("workerTuning.value.unavailable");
  if (isSize(setting)) return sizeText(t, value) ?? value;
  return setting === "effort" ? effortLabel(t, value) : setting === "model" ? modelLabel(t, value) : value;
}

/** The server's reasons that have fixed words (`why`, `note` and `because`), and what they are called here. */
export const REASONS: Readonly<Record<string, MessageId>> = {
  "the workers of this installation have no pods of their own": "workerTuning.reason.noPods",
  "the values of the project keep changing, try again": "workerTuning.reason.keepsChanging",
  "the project was removed and added again, and its old values are not deleted yet": "workerTuning.reason.ofRemoved",
  "the template or the values of the workers could not be read": "workerTuning.reason.unreadable",
  "the template could not be read, try again": "workerTuning.reason.templateUnreadable",
  "the limits could not be read, try again": "workerTuning.reason.limitsUnreadable",
  "the cluster did not take it": "workerTuning.reason.clusterDidNotTake",
  "that is what the next worker gets already": "workerTuning.reason.noChange",
  "it gives the workers more now, which its evidence does not support": "workerTuning.reason.unsupported",
  "the memory value is not a quantity like 8Gi": "workerTuning.reason.memoryForm",
  "the cpu value is not a quantity like 500m": "workerTuning.reason.cpuForm",
  "the value is no name that a CLI can have": "workerTuning.reason.nameForm",
};

/** The server's reason `why` in the user's language; one that this client does not know as it came. */
export function reasonText(t: T, why: string): string {
  if (Object.hasOwn(REASONS, why)) return t(REASONS[why]!);
  const [, setting, now, then] = /^(memory|cpu|model|effort) is (.+) now, no longer (.+)$/.exec(why) ?? [];
  if (setting && now && then) return t("workerTuning.reason.valueChanged", { setting: settingName(t, setting), now: valueText(t, setting, now), then: valueText(t, setting, then) });
  const [, limit] = /^the largest limit was lowered to (.+), below the proposed value$/.exec(why) ?? [];
  if (limit) return t("workerTuning.reason.limitLowered", { limit: sizeText(t, limit) ?? limit });
  const [, detail] = /^the cluster refused it: (.+)$/s.exec(why) ?? [];
  return detail ? t("workerTuning.reason.clusterRefused", { detail }) : why;
}

/** The title of `question`: a proposal's in the user's language, else its subject. */
export function questionTitle(t: T, question: QuestionRow, project: (identity: string) => string): string {
  const p = question.proposal;
  return p ? t("proposal.title", { setting: p.setting, project: project(p.project) }) : question.subject;
}

const KINDS: Record<Cited["kind"], MessageId> = {
  out_of_memory: "proposal.evidence.outOfMemory",
  error: "proposal.evidence.error",
  evicted: "proposal.evidence.evicted",
  no_room: "proposal.evidence.noRoom",
  script_failed: "proposal.evidence.scriptFailed",
  could_not_start: "proposal.evidence.couldNotStart",
  unknown: "proposal.evidence.unknown",
  memory_use: "proposal.evidence.memoryUse",
  cpu_use: "proposal.evidence.cpuUse",
};

/** One piece of evidence on one line: what, how often, when last, what was measured, the limit then, and the task. */
export function evidenceText(t: T, e: Cited, when: string, task: string | undefined): string {
  const measured = sizeText(t, e.measured);
  const limit = e.value_in_force ? sizeText(t, e.value_in_force) : undefined;
  return [
    t(KINDS[e.kind]),
    t("proposal.evidence.count", { count: e.count }),
    t("proposal.evidence.last", { when }),
    ...(measured ? [t("proposal.evidence.measured", { value: measured })] : []),
    ...(typeof e.exit_code === "number" ? [t("proposal.evidence.exitCode", { code: String(e.exit_code) })] : []),
    ...(limit ? [t("proposal.evidence.limit", { value: limit })] : []),
    ...(task ? [t("proposal.evidence.task", { task })] : []),
  ].join(" · ");
}

/** Whom the change reaches: a size comes with a worker's next pod, a model and an effort only with the next worker. */
export function affectsText(t: T, { setting, affects }: WorkerProposal): string {
  if (affects.workers === 0) return t("proposal.affects.none");
  const reach = t(isSize(setting) ? "proposal.affects" : "proposal.affects.choice", { count: affects.workers });
  return affects.restarts > 0 ? `${reach} ${t("proposal.restarts", { count: affects.restarts })}` : reach;
}

/** What became of a proposal that takes no answer (any more); `undefined` of an open one. */
export function closedText(t: T, question: QuestionRow, p: WorkerProposal): string | undefined {
  const name = question.answered_by?.name ?? "";
  switch (p.state) {
    case "open":
      return undefined;
    case "applying":
      return t("proposal.outcome.settling");
    case "confirmed":
      return t("proposal.outcome.confirmed", { name });
    case "declined":
      return t("proposal.outcome.declined", { name });
    case "replaced":
      return t("proposal.outcome.replaced");
    case "withdrawn":
      return t("proposal.outcome.withdrawn");
    case "outdated":
      return t("proposal.outcome.outdated", { why: reasonText(t, p.note ?? "") });
  }
}

/** An answer that changed nothing and left its proposal open; `settled`: an unclear one was given up since. */
export const keptOpenText = (t: T, o: ProposalOutcome, settled: boolean): string | undefined =>
  o.outcome === "not_written" ? t("proposal.outcome.notWritten", { why: reasonText(t, o.why) }) : o.outcome === "settling" ? t(settled ? "proposal.outcome.notTaken" : "proposal.outcome.settling") : undefined;

/** What came of a revert. */
export function revertText(t: T, o: RevertOutcome): string {
  switch (o.outcome) {
    case "reverted":
      return t("workerSettings.revert.done");
    case "not_in_force":
      return t("workerSettings.revert.notInForce");
    case "not_written":
      return t("workerSettings.revert.notWritten", { why: reasonText(t, o.why) });
    case "settling":
      return t("workerSettings.revert.settling");
  }
}
