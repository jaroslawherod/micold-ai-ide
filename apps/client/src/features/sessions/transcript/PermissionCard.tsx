// A permission prompt under its tool call (#2061 T057, US3 scenario 2): Allow, Always allow or Deny
// with a message for a tool; approve or keep planning for a plan; one answer per question. Once
// resolved (here, in another window, or withdrawn) it shows how it ended and offers nothing more.
import React, { useState } from "react";
import { View } from "react-native";
import { assertNever, type DaemonId, type PermissionChoice, type PermissionResolution, type PromptAnswer, type SessionId } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { spacing } from "../../../theme/tokens.generated";
import { errorKeyOf } from "../../../platform/api/errors";
import { FullInputDialog } from "./FullInputDialog";
import { Markdown } from "./markdown";
import { QuestionList } from "./QuestionList";
import { AppBanner, AppButton, AppCard, AppPill, AppText, AppTextField, type Emphasis } from "../../../ui";
import { WhenMayChange } from "../../../ui/WhenMayChange";
import type { HeldPrompt } from "./stream";

const RESOLUTION: Record<PermissionResolution, MessageId> = {
  allowed: "permission.resolved.allowed",
  allowed_always: "permission.resolved.allowedAlways",
  denied: "permission.resolved.denied",
  plan_approved: "permission.resolved.planApproved",
  kept_planning: "permission.resolved.keptPlanning",
  answered: "permission.resolved.answered",
  declined: "permission.resolved.declined",
  withdrawn: "permission.resolved.withdrawn",
};

export interface PermissionCardProps {
  daemon: DaemonId;
  sessionId: SessionId;
  held: HeldPrompt;
  /** False while answering is not possible (disconnected). */
  enabled: boolean;
}

export function PermissionCard({ daemon, sessionId, held, enabled }: PermissionCardProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const { prompt, resolution } = held;
  const [busy, setBusy] = useState(false);
  // Delivered: nothing more to answer while the resolution is on its way.
  const [delivered, setDelivered] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const [message, setMessage] = useState("");
  const [answers, setAnswers] = useState<string[][]>(() => (prompt.ask.kind === "question" ? prompt.ask.questions.map(() => []) : []));
  const [whole, setWhole] = useState(false);
  const can = enabled && !busy && !delivered && resolution === null;

  const answer = (choice: PermissionChoice) => {
    if (!can) return;
    setBusy(true);
    setFailure(null);
    orchestrator.answerPermission({ daemon, session: sessionId }, prompt.id, choice).then(
      () => {
        setBusy(false);
        setDelivered(true);
      },
      (err: unknown) => {
        setBusy(false);
        setFailure(errorKeyOf(err));
      },
    );
  };
  const note = message.trim() === "" ? {} : { message: message.trim() };
  const toggle = (q: number, label: string, multi: boolean) =>
    setAnswers((all) => all.map((chosen, i) => (i !== q ? chosen : chosen.includes(label) ? chosen.filter((l) => l !== label) : multi ? [...chosen, label] : [label])));

  const button = (testID: string, label: MessageId, choice: PermissionChoice, emphasis: Emphasis = "tonal") => (
    <AppButton testID={testID} emphasis={emphasis} disabled={!can} onPress={() => answer(choice)} label={t(label)} />
  );
  // The way forward comes last (R-BTN-2).
  const row = (children: React.ReactNode) => <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: spacing.sm }}>{children}</View>;
  const noteField = (label: MessageId) => <AppTextField testID="permission-message" label={t(label)} value={message} onChangeText={setMessage} disabled={!can} />;

  const actions = () => {
    const ask = prompt.ask;
    switch (ask.kind) {
      case "tool":
        return (
          <>
            {noteField("permission.denyMessage")}
            {prompt.always_allow ? (
              <AppText role="caption" tone="muted">
                {t("permission.alwaysAllowRule", { rule: prompt.always_allow })}
              </AppText>
            ) : null}
            {row(
              <>
                {button("permission-deny", "permission.deny", { kind: "deny", ...note })}
                {prompt.always_allow ? button("permission-always", "permission.alwaysAllow", { kind: "always_allow" }) : null}
                {button("permission-allow", "permission.allow", { kind: "allow" }, "primary")}
              </>,
            )}
          </>
        );
      case "plan_approval":
        return (
          <>
            <Markdown source={ask.plan} final />
            {noteField("permission.planNote")}
            {row(
              <>
                {button("permission-keep-planning", "permission.keepPlanning", message.trim() === "" ? { kind: "keep_planning" } : { kind: "keep_planning", note: message.trim() })}
                {button("permission-approve", "permission.approve", { kind: "approve_plan", accept_edits: false })}
                {button("permission-approve-edits", "permission.approveAcceptEdits", { kind: "approve_plan", accept_edits: true }, "primary")}
              </>,
            )}
          </>
        );
      case "question": {
        const chosen: PromptAnswer[] = answers.map((labels) => ({ labels }));
        const complete = answers.every((labels) => labels.length > 0);
        return (
          <>
            <QuestionList questions={ask.questions} chosen={answers} disabled={!can} onToggle={(q, label) => toggle(q, label, ask.questions[q]?.multi_select ?? false)} />
            {row(
              <>
                {button("permission-decline", "permission.decline", { kind: "decline_question" }, "text")}
                <AppButton testID="permission-answer" emphasis="primary" disabled={!can || !complete} onPress={() => answer({ kind: "answer", answers: chosen })} label={t("permission.answer")} />
              </>,
            )}
          </>
        );
      }
      default:
        return assertNever(ask);
    }
  };

  // What a viewer sees in place of the answers (#1736 FR-004): the plan to approve and the questions
  // asked are information; their choices stay disabled and nothing can be sent.
  const readOnly = () => {
    const ask = prompt.ask;
    if (ask.kind === "plan_approval") return <Markdown source={ask.plan} final />;
    if (ask.kind === "question") return <QuestionList questions={ask.questions} chosen={ask.questions.map(() => [])} disabled onToggle={() => undefined} />;
    return null;
  };

  // Attention while it waits for an answer (#2296 FR-007): the warning edge, thicker at the start, with
  // the "Needs your answer" word, so the state never rests on colour alone.
  const waiting = resolution === null;
  return (
    <AppCard testID="permission-card" label={t("permission.label", { tool: prompt.tool_name })} gap="sm" {...(waiting ? { status: "warning" as const } : {})}>
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", justifyContent: "space-between", gap: spacing.sm }}>
        <AppText role="label">{t("permission.label", { tool: prompt.tool_name })}</AppText>
        {waiting ? <AppPill tone="warning" icon="help-circle-outline" textTestID="permission-attention" label={t("permission.needsAnswer")} /> : null}
      </View>
      {prompt.ask.kind === "question" ? null : (
        <AppText role="code" selectable>
          {prompt.input_preview}
          {prompt.input_truncated ? "…" : ""}
        </AppText>
      )}
      {waiting && prompt.input_truncated && prompt.ask.kind !== "question" ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm }}>
          <AppText role="caption" tone="muted">
            {t("permission.cut")}
          </AppText>
          <AppButton testID="permission-show-all" label={t("permission.showAll")} disabled={!enabled} onPress={() => setWhole(true)} />
        </View>
      ) : null}
      {whole ? <FullInputDialog tool={prompt.tool_name} enabled={enabled} read={() => orchestrator.readPermissionInput({ daemon, session: sessionId }, prompt.id)} onClose={() => setWhole(false)} /> : null}
      {waiting ? (
        <WhenMayChange fallback={readOnly()}>{actions()}</WhenMayChange>
      ) : (
        <AppText testID="permission-resolution" tone="muted">
          {t(RESOLUTION[resolution])}
        </AppText>
      )}
      {failure ? <AppBanner tone="error" testID="permission-failure" text={`${t("permission.failed")} ${t(failure)}`} /> : null}
    </AppCard>
  );
}
