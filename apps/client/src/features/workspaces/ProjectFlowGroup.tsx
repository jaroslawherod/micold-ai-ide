// What a project's flow combines to (#3061 US3, FR-019 to FR-023): each action with its column, each step with its
// kind, its layer and its conditions, and each skip with its reason; or every mistake in the files; or why they could
// not be read. It is read when the settings are shown, and again when asked, and changes nothing, so every role has it.
// What the project's own files say stays as it is, as text.
import React, { useCallback, useMemo } from "react";
import { View } from "react-native";
import type { GithubTokenEntry, PromptForm, ProjectFlow, ProjectFlowAction, ProjectFlowStep, RegistryProjectEntry, TaskPhase } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useRead, useReloadOn } from "../../platform/api/useRead";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { FLOW_MISTAKES_DOCS_URL } from "../../platform/docs";
import { spacing } from "../../theme/tokens.generated";
import { AppBanner, AppButton, AppText, ReadNote } from "../../ui";
import { AppPill } from "../../ui/AppPill";
import { DocsLink } from "../../ui/DocsLink";
import { FLOW_UNREAD_KEY, PHASE_KEY } from "../coordination/board";
import { FlowMistakes } from "../coordination/FlowMistakes";
import { STEP_STATE, WithCode, WithCommit } from "../coordination/stepTexts";
import { useProjectRepositories } from "./ProjectRepositories";

const WORKER_PROMPT = ".micold/prompts/worker.md";
const PROMPT_KEY: Record<Exclude<PromptForm, "none">, MessageId> = {
  addition: "settings.project.flow.addition",
  replacement: "settings.project.flow.replacement",
};
const LAYER_KEY: Record<ProjectFlowStep["layer"], MessageId> = {
  framework: "settings.project.flow.layer.framework",
  preset: "settings.project.flow.layer.preset",
  project: "settings.project.flow.layer.project",
};
/** The kinds of this release; a newer orchestrator's is shown by its own word. */
const KIND_KEY: Record<string, MessageId> = {
  command: "settings.project.flow.kind.command",
  prompt: "settings.project.flow.kind.prompt",
  skill: "settings.project.flow.kind.skill",
  review: "settings.project.flow.kind.review",
};

type Combined = Extract<ProjectFlow, { kind: "combined" }>;
type Again = { label: string; onPress(): void; loading: boolean; testID: string };

type Props = {
  project: RegistryProjectEntry;
  /** The orchestrator's saved tokens, where they can be changed: a new list may read the flow differently. */
  tokens?: GithubTokenEntry[];
  /** That of an action's heading: one below the heading of the group's card. */
  headingLevel?: number;
};

export function ProjectFlowGroup({ project, tokens, headingLevel = 5 }: Props) {
  const t = useT();
  const { orchestrator } = useApi();
  const id = project.identity;
  const read = useRead(useCallback(() => orchestrator.getProjectFlow(id), [orchestrator, id]));
  // What the answer is made from that can change while it is shown (#3061, FR-019).
  const repositories = JSON.stringify([useProjectRepositories(project).map((r) => [r.label, r.url, r.defaultBranch, r.harness]), project.token, project.tokenChoice]);
  useReloadOn(read.reload, useMemo(() => ({ repositories, tokens }), [repositories, tokens]));
  const testID = `project-flow-${id}`;
  const flow = read.value;
  // Once, and not beside the retry of a request that failed.
  const again: Again | undefined =
    flow && !read.failure ? { label: t("settings.project.flow.readAgain"), onPress: read.reload, loading: read.loading, testID: `${testID}-again` } : undefined;
  return (
    <View style={{ gap: spacing.md }}>
      <ReadNote read={read} name={t("settings.project.flow.title")} testID={testID} onRetry={read.reload} />
      {flow?.kind === "combined" ? <CombinedFlow flow={flow} again={again} testID={testID} headingLevel={headingLevel} /> : null}
      {flow?.kind === "mistakes" ? (
        <View style={{ gap: spacing.xs }}>
          <AppBanner tone="error" testID={`${testID}-mistakes`} text={t("settings.project.flow.mistakes", { commit: flow.commit.slice(0, 7) })} action={again} />
          <FlowMistakes mistakes={flow.mistakes} more={flow.more} testID={`${testID}-mistake`} />
          <DocsLink url={FLOW_MISTAKES_DOCS_URL} label={t("board.flowRefusal.mistakesDocs")} testID={`${testID}-docs`} />
        </View>
      ) : null}
      {flow?.kind === "unreadable" ? (
        <View style={{ gap: spacing.xs }}>
          <AppBanner tone="error" testID={`${testID}-unreadable`} text={t(FLOW_UNREAD_KEY[flow.reason])} action={again} />
          <AppText role="caption" tone="muted">
            {flow.detail}
          </AppText>
        </View>
      ) : null}
    </View>
  );
}

function CombinedFlow({ flow, again, testID, headingLevel }: { flow: Combined; again: Again | undefined; testID: string; headingLevel: number }) {
  const t = useT();
  const form = flow.worker_prompt;
  // Under a replacement the worker goes through nothing but what still has a step.
  const actions = form === "replacement" ? flow.actions.filter((a) => a.steps.length > 0 || a.skipped != null) : flow.actions;
  return (
    <>
      {form !== "none" ? (
        <AppBanner tone="info" testID={`${testID}-prompt`} text={t(PROMPT_KEY[form], { file: WORKER_PROMPT })} action={again} />
      ) : null}
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
        <View style={{ flexGrow: 1, flexShrink: 1, minWidth: 0 }}>
          <AppText role="caption" tone="muted">
            <WithCommit t={t} id="settings.project.flow.read" commit={flow.commit} values={{ repository: flow.repository }} />
          </AppText>
        </View>
        {form === "none" && again ? <AppButton {...again} /> : null}
      </View>
      {/* Under a replacement no flow is gone through, so none is said to be in force. */}
      {flow.has_files ? null : <AppText>{t(form === "replacement" ? "settings.project.flow.noFilesReplaced" : "settings.project.flow.noFiles")}</AppText>}
      {flow.flows?.length ? (
        <AppText role="caption" tone="muted" testID={`${testID}-flows`}>
          {t("settings.project.flow.flows", { flows: flow.flows.join(", ") })}
        </AppText>
      ) : null}
      {actions.map((action) => (
        <Action key={action.action} action={action} headingLevel={headingLevel} />
      ))}
      {flow.warnings.map((warning, at) => (
        <AppText key={at} role="caption" tone="muted">
          {warning}
        </AppText>
      ))}
    </>
  );
}

function Action({ action, headingLevel }: { action: ProjectFlowAction; headingLevel: number }) {
  const t = useT();
  const column = PHASE_KEY[action.column as TaskPhase];
  const skipped = action.skipped != null;
  return (
    <View testID={`project-flow-action-${action.action}`} style={{ gap: spacing.xs }}>
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
        <AppText role="bodyStrong" accessibilityRole="header" level={headingLevel}>
          {`${action.action} · ${column ? t(column) : action.column}`}
        </AppText>
        {skipped ? <AppPill label={t("board.steps.state.skipped")} icon={STEP_STATE.left_out.icon} /> : null}
      </View>
      {skipped ? (
        <AppText role="caption" tone="muted">
          {action.skipped}
        </AppText>
      ) : null}
      {action.steps.map((step, at) => (
        <Step key={step.id} step={step} number={at + 1} />
      ))}
      {!skipped && action.steps.length === 0 ? (
        <AppText role="caption" tone="muted">
          {t("board.steps.nothingToDo")}
        </AppText>
      ) : null}
    </View>
  );
}

/** `a, b or c`: the flows of which a step needs one. */
function oneOf(t: ReturnType<typeof useT>, names: readonly string[]): string {
  const last = names.at(-1)!;
  return names.length < 2 ? last : t("settings.project.flow.or", { first: names.slice(0, -1).join(", "), last });
}

function Step({ step, number }: { step: ProjectFlowStep; number: number }) {
  const t = useT();
  const kind = KIND_KEY[step.kind];
  const what = [
    kind ? t(kind) : step.kind,
    t(LAYER_KEY[step.layer]),
    step.paths.length ? <WithCode t={t} id="settings.project.flow.when.paths" name="paths" code={step.paths.join(", ")} /> : null,
    step.labels.length ? t("settings.project.flow.when.labels", { labels: step.labels.join(", ") }) : null,
    step.flow?.length ? t("settings.project.flow.when.flow", { flow: oneOf(t, step.flow) }) : null,
  ];
  return (
    <View testID={`project-flow-step-${step.id}`} style={{ paddingStart: spacing.sm }}>
      <AppText>{`${number}. ${step.name}`}</AppText>
      <AppText role="caption" tone="muted">
        {what.filter(Boolean).map((part, at) => (
          <React.Fragment key={at}>
            {at ? " · " : null}
            {part}
          </React.Fragment>
        ))}
      </AppText>
    </View>
  );
}
