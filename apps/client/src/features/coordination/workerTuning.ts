// A coordinator's proposal and the settings of a project's workers, in the user's words (#2996 M9, FR-009,
// FR-031, FR-034): what a setting, a value, an outcome and a piece of evidence is called. The server's option
// strings and subject are never shown.
import type { Cited, ProposalOutcome, QuestionRow, RevertOutcome, WorkerProposal, WorkerSettingRow } from "@micold/protocol";
import type { Translator } from "../../i18n/translator";
import type { MessageId } from "../../i18n/catalog";
import { effortLabel, modelLabel } from "../sessions/transcript/sessionChoices";

type T = Translator["t"];
type PodMemory = NonNullable<WorkerProposal["memory"]>["next"];
type ScriptRun = NonNullable<WorkerSettingRow["script"]>;

const SETTINGS: Readonly<Record<string, MessageId>> = {
  memory: "workerTuning.setting.memory",
  memory_request: "workerTuning.setting.memoryRequest",
  cpu: "workerTuning.setting.cpu",
  model: "workerTuning.setting.model",
  effort: "workerTuning.setting.effort",
  startup_script: "workerTuning.setting.script",
  instructions: "workerTuning.setting.instructions",
  env: "workerTuning.setting.env",
  skill: "workerTuning.setting.skill",
  hook: "workerTuning.setting.hook",
  mcp_server: "workerTuning.setting.mcpServer",
};

/** The kind of `setting` and, of a variable or an addition, its own name; `undefined` for one that this client does not know. */
function parts(setting: string): { kind: string; name: string } | undefined {
  const [kind, name] = /^(env|skill|hook|mcp_server):(.+)$/s.exec(setting)?.slice(1) ?? [setting, ""];
  return Object.hasOwn(SETTINGS, kind!) ? { kind: kind!, name: name! } : undefined;
}

/** The name of `setting`; one that this client does not know has its own. */
export function settingName(t: T, setting: string): string {
  const known = parts(setting);
  return known ? t(SETTINGS[known.kind]!, { name: known.name }) : setting;
}

/** The settings that a project has or has not, whose value is taken as it is: no word of the server stands for it. */
export const isText = (setting: string): boolean => !["memory", "memory_request", "cpu", "model", "effort", undefined].includes(parts(setting)?.kind);
const ONE_LINE = 80;
/** Whether `value` is named by its size, and shown whole below. */
export const isLong = (setting: string, value: string | null | undefined): value is string =>
  typeof value === "string" && isText(setting) && (parts(setting)!.kind !== "env" || value.length > ONE_LINE || value.includes("\n"));
/** What is not seen in a text, or changes how the text around it is shown: controls but for tab and newline, marks
 *  of direction, and characters without a width or a form. An emoji's variation selector is none of them. */
// eslint-disable-next-line no-control-regex, no-misleading-character-class
const HIDDEN = /[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u00ad\u034f\u061c\u115f\u1160\u17b4\u17b5\u180b-\u180f\u200b-\u200f\u2028-\u202e\u2060-\u206f\u3164\ufe00-\ufe0d\ufeff\uffa0\ufff0-\ufffb\u{e0000}-\u{e0fff}]/gu;
/** `text` with each such character as its code, so that who confirms it reads all that is in it. */
export const visible = (text: string): string => text.replace(HIDDEN, (c) => `[U+${c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, "0")}]`);
/** The lines of `text`; the last one may have no end. */
export const linesOf = (text: string): number => text.replace(/\n$/, "").split("\n").length;

const isSize = (setting: string) => setting === "memory" || setting === "memory_request" || setting === "cpu";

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
  if (isText(setting)) {
    if (value === null || value === undefined) return t("workerTuning.value.none");
    if (value === "") return t("workerTuning.value.empty");
    if (!isLong(setting, value)) return visible(value);
    const lines = linesOf(value);
    return parts(setting)!.kind === "env" && lines === 1 ? `${visible(value.slice(0, ONE_LINE))}\u2026` : t("workerTuning.value.lines", { count: lines });
  }
  const unset = value === null || value === undefined || value === "default";
  // Without a request of its own a project has the template's, or its limit (#3110).
  if (unset && setting === "memory_request") return t("workerTuning.value.noRequest");
  if (unset) return t(isSize(setting) ? "workerTuning.value.template" : "workerTuning.value.cli");
  if (value === "unknown") return t("workerTuning.value.unknown");
  if (value === "unavailable") return t("workerTuning.value.unavailable");
  if (isSize(setting)) return sizeText(t, value) ?? value;
  return setting === "effort" ? effortLabel(t, value) : setting === "model" ? modelLabel(t, value) : value;
}

/** What a pod requests, and whether that is its limit because nobody set a request (#3110). */
export const requestText = (t: T, { request, follows }: PodMemory): string => {
  const value = valueText(t, "memory_request", request);
  return follows ? t("proposal.next.follows", { value }) : value;
};

/** What a proposal of `p` has now and asks for. Of a memory value the next pod says what a removal comes to. */
export function proposedValues(t: T, p: WorkerProposal): { old: string; next: string } {
  const stored = { old: valueText(t, p.setting, p.old_value), next: valueText(t, p.setting, p.new_value) };
  if (p.state !== "open" || !p.memory) return stored;
  const { now, next } = p.memory;
  const ofRequest = p.setting === "memory_request";
  const removed = ofRequest && next.follows ? "proposal.removed.limit" : "proposal.removed.template";
  return {
    old: ofRequest ? requestText(t, now) : valueText(t, p.setting, now.limit),
    next: typeof p.new_value === "string" ? stored.next : t(removed, { value: valueText(t, p.setting, ofRequest ? next.request : next.limit) }),
  };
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
  "the start-up script is another one now": "workerTuning.reason.otherScript",
  "the worker's CLI cannot take it": "workerTuning.reason.cliCannot",
  "the worker does not use it": "workerTuning.reason.notUsed",
  "the text is empty": "workerTuning.reason.empty",
  "the value holds a NUL character": "workerTuning.reason.nul",
  "a variable's name has letters, digits and underscores, and starts with no digit": "workerTuning.reason.variableName",
  "a skill's, a hook's or a server's name has at most 64 letters, digits, hyphens and underscores, and starts with a letter or a digit": "workerTuning.reason.additionName",
  "the name looks like that of a credential; a value that is stored and shown must hold none": "workerTuning.reason.secretName",
  "it holds what looks like a credential; a value that is stored and shown must hold none": "workerTuning.reason.secret",
  "it holds what looks like a credential": "workerTuning.reason.secret",
  "the product sets this variable, or it changes sign-in, permissions or where the worker sends its requests": "workerTuning.reason.reserved",
  "it names permission rules, and no addition changes what a worker may do": "workerTuning.reason.permission",
};

/** A value in a reason of the server, which names a text by its size. */
function saidValue(t: T, setting: string, said: string): string {
  if (setting === "memory_request" && said === "the memory limit") return t("workerTuning.value.sameAsLimit");
  if (!isText(setting)) return valueText(t, setting, said);
  const [, lines] = /^a (?:script|text) of (\d+) lines?$/.exec(said) ?? [];
  if (lines && parts(setting)!.kind !== "env") return t("workerTuning.value.lines", { count: Number(lines) });
  return said === "none" ? t("workerTuning.value.none") : said === "" ? t("workerTuning.value.empty") : visible(said);
}

/** The server's reason `why` in the user's language; one that this client does not know as it came. */
export function reasonText(t: T, why: string): string {
  if (Object.hasOwn(REASONS, why)) return t(REASONS[why]!);
  const [, setting, now, then] = /^(\S+) is (.*) now, no longer (.*)$/.exec(why) ?? [];
  if (setting && now !== undefined && then !== undefined && parts(setting)) return t("workerTuning.reason.valueChanged", { setting: settingName(t, setting), now: saidValue(t, setting, now), then: saidValue(t, setting, then) });
  const [, inForce] = /^the memory request can be at most the memory limit in force, (.+)$/.exec(why) ?? [];
  if (inForce) return t("workerTuning.reason.requestAboveLimit", { limit: sizeText(t, inForce) ?? inForce });
  const [, request] = /^the project's memory request, (.+), would be above this memory limit: change the request first$/.exec(why) ?? [];
  if (request) return t("workerTuning.reason.limitBelowRequest", { request: sizeText(t, request) ?? request });
  const [, repository] = /^set by the repository (.+)$/.exec(why) ?? [];
  if (repository) return t("workerTuning.reason.ofRepository", { repository });
  const [, max, size] = /^one value has at most (\d+) bytes, and this one has (\d+)$/.exec(why) ?? [];
  if (max && size) return t("workerTuning.reason.tooLarge", { max: Number(max), size: Number(size) });
  // The form itself is told to the coordinator, which writes the text.
  const [form] = /^(a skill is the text of|a hook is \{|an MCP server is \{)/.exec(why) ?? [];
  if (form) return t("workerTuning.reason.form", { kind: form.startsWith("a skill") ? "skill" : form.startsWith("a hook") ? "hook" : "server" });
  const [, limit] = /^the largest limit was lowered to (.+), below the proposed value$/.exec(why) ?? [];
  if (limit) return t("workerTuning.reason.limitLowered", { limit: sizeText(t, limit) ?? limit });
  const [, detail] = /^the cluster refused it: (.+)$/s.exec(why) ?? [];
  return detail ? t("workerTuning.reason.clusterRefused", { detail }) : why;
}

/** The title of `question`: a proposal's in the user's language, else its subject. */
export function questionTitle(t: T, question: QuestionRow, project: (identity: string) => string): string {
  const p = question.proposal;
  if (question.go_ahead) return t("question.goAhead.title", { title: question.go_ahead.title });
  if (!p) return question.subject;
  const { kind, name } = parts(p.setting) ?? { kind: p.setting, name: "" };
  return t("proposal.title", { setting: kind, name, project: project(p.project) });
}

const KINDS: Record<Cited["kind"], MessageId> = {
  out_of_memory: "proposal.evidence.outOfMemory",
  error: "proposal.evidence.error",
  evicted: "proposal.evidence.evicted",
  evicted_for_memory: "proposal.evidence.evictedForMemory",
  no_room: "proposal.evidence.noRoom",
  script_failed: "proposal.evidence.scriptFailed",
  could_not_start: "proposal.evidence.couldNotStart",
  unknown: "proposal.evidence.unknown",
  memory_use: "proposal.evidence.memoryUse",
  cpu_use: "proposal.evidence.cpuUse",
};

/** One piece of evidence on one line: what, how often, when last, what was measured, the limit and the request then, and the task. */
export function evidenceText(t: T, e: Cited, when: string, task: string | undefined): string {
  const measured = sizeText(t, e.measured);
  const limit = e.value_in_force ? sizeText(t, e.value_in_force) : undefined;
  const request = e.request_in_force ? sizeText(t, e.request_in_force) : undefined;
  return [
    t(KINDS[e.kind]),
    t("proposal.evidence.count", { count: e.count }),
    t("proposal.evidence.last", { when }),
    ...(measured ? [t("proposal.evidence.measured", { value: measured })] : []),
    ...(typeof e.exit_code === "number" ? [t("proposal.evidence.exitCode", { code: String(e.exit_code) })] : []),
    ...(limit ? [t("proposal.evidence.limit", { value: limit })] : []),
    ...(request ? [t("proposal.evidence.request", { value: request })] : e.request_in_force ? [t("proposal.evidence.requestUnknown")] : []),
    ...(task ? [t("proposal.evidence.task", { task })] : []),
  ].join(" · ");
}

/** How a start-up script ran, and for how long. */
export function runText(t: T, { result, exit_code: code, duration_ms: ms }: ScriptRun): string {
  const time = t("workerSettings.script.time", { count: Math.round(ms / 100) / 10 });
  if (result === "ok") return t("workerSettings.script.ok", { time });
  if (result === "timed_out") return t("workerSettings.script.timedOut", { time });
  return typeof code === "number" ? t("workerSettings.script.failedWith", { code: String(code), time }) : t("workerSettings.script.failed", { time });
}

/** Whom the change reaches: a size or a text comes with a worker's next pod, a model and an effort only with the next worker.
 *  Of a memory value also what starts again for it: a killed worker for a larger limit, none for a request (#3110). */
export function affectsText(t: T, { setting, affects }: WorkerProposal): string {
  const reach = affects.workers === 0 ? t("proposal.affects.none") : t(isSize(setting) || isText(setting) ? "proposal.affects" : "proposal.affects.choice", { count: affects.workers });
  if (affects.restarts > 0) return `${reach} ${t("proposal.restarts", { count: affects.restarts })}`;
  if (setting === "memory") return `${reach} ${t("proposal.restarts.limit")}`;
  return setting === "memory_request" ? `${reach} ${t("proposal.restarts.request")}` : reach;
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
