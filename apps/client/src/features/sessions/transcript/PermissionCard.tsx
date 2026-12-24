// A permission prompt under its tool call (#2061 T057, US3 scenario 2): Allow, Always allow or Deny
// with a message for a tool; approve or keep planning for a plan; one answer per question. Once
// resolved (here, in another window, or withdrawn) it shows how it ended and offers nothing more.
import React, { useState } from "react";
import { View } from "react-native";
import { Button, Text, TextInput, useTheme } from "react-native-paper";
import { assertNever, type DaemonId, type PermissionChoice, type PermissionResolution, type PromptAnswer, type SessionId } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { monoFamily } from "../../../platform/fonts";
import type { AppTheme } from "../../../theme/buildTheme";
import { shape, spacing } from "../../../theme/tokens.generated";
import { errorKeyOf } from "../../../platform/api/errors";
import { Markdown } from "./markdown";
import { QuestionList } from "./QuestionList";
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
  const theme = useTheme() as AppTheme;
  const { orchestrator } = useApi();
  const { prompt, resolution } = held;
  const [busy, setBusy] = useState(false);
  // Delivered: nothing more to answer while the resolution is on its way.
  const [delivered, setDelivered] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const [message, setMessage] = useState("");
  const [answers, setAnswers] = useState<string[][]>(() => (prompt.ask.kind === "question" ? prompt.ask.questions.map(() => []) : []));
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

  const button = (testID: string, label: MessageId, choice: PermissionChoice, mode: "contained" | "outlined" = "outlined") => (
    <Button testID={testID} mode={mode} disabled={!can} onPress={() => answer(choice)} accessibilityLabel={t(label)}>
      {t(label)}
    </Button>
  );

  const actions = () => {
    const ask = prompt.ask;
    switch (ask.kind) {
      case "tool":
        return (
          <>
            <TextInput testID="permission-message" mode="outlined" dense label={t("permission.denyMessage")} accessibilityLabel={t("permission.denyMessage")} value={message} onChangeText={setMessage} disabled={!can} />
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
              {button("permission-allow", "permission.allow", { kind: "allow" }, "contained")}
              {prompt.always_allow ? button("permission-always", "permission.alwaysAllow", { kind: "always_allow" }) : null}
              {button("permission-deny", "permission.deny", { kind: "deny", ...note })}
            </View>
            {prompt.always_allow ? (
              <Text variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
                {t("permission.alwaysAllowRule", { rule: prompt.always_allow })}
              </Text>
            ) : null}
          </>
        );
      case "plan_approval":
        return (
          <>
            <Markdown source={ask.plan} final />
            <TextInput testID="permission-message" mode="outlined" dense label={t("permission.planNote")} accessibilityLabel={t("permission.planNote")} value={message} onChangeText={setMessage} disabled={!can} />
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
              {button("permission-approve-edits", "permission.approveAcceptEdits", { kind: "approve_plan", accept_edits: true }, "contained")}
              {button("permission-approve", "permission.approve", { kind: "approve_plan", accept_edits: false })}
              {button("permission-keep-planning", "permission.keepPlanning", message.trim() === "" ? { kind: "keep_planning" } : { kind: "keep_planning", note: message.trim() })}
            </View>
          </>
        );
      case "question": {
        const chosen: PromptAnswer[] = answers.map((labels) => ({ labels }));
        const complete = answers.every((labels) => labels.length > 0);
        return (
          <>
            <QuestionList questions={ask.questions} chosen={answers} disabled={!can} onToggle={(q, label) => toggle(q, label, ask.questions[q]?.multi_select ?? false)} />
            <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.sm }}>
              <Button testID="permission-answer" mode="contained" disabled={!can || !complete} onPress={() => answer({ kind: "answer", answers: chosen })} accessibilityLabel={t("permission.answer")}>
                {t("permission.answer")}
              </Button>
              {button("permission-decline", "permission.decline", { kind: "decline_question" })}
            </View>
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

  return (
    <View
      testID="permission-card"
      accessibilityLabel={t("permission.label", { tool: prompt.tool_name })}
      role="group"
      style={{
        gap: spacing.sm,
        padding: spacing.sm,
        borderRadius: shape.medium,
        // Attention while it waits for an answer (#2296 FR-007): a thick start bar and a tinted fill,
        // with the "Needs your answer" word, so the state never rests on colour alone.
        borderWidth: 1,
        borderStartWidth: resolution === null ? 4 : 1,
        borderColor: resolution === null ? theme.extraColors.warning : theme.colors.outlineVariant,
        backgroundColor: resolution === null ? theme.extraColors.warningContainer : undefined,
      }}
    >
      {resolution === null ? (
        <Text testID="permission-attention" variant="labelSmall" style={{ color: theme.extraColors.onWarningContainer }}>
          {t("permission.needsAnswer")}
        </Text>
      ) : null}
      <Text variant="labelLarge" style={resolution === null ? { color: theme.extraColors.onWarningContainer } : undefined}>
        {t("permission.label", { tool: prompt.tool_name })}
      </Text>
      {prompt.ask.kind === "question" ? null : (
        <Text variant="bodySmall" selectable style={{ fontFamily: monoFamily }}>
          {prompt.input_preview}
          {prompt.input_truncated ? "…" : ""}
        </Text>
      )}
      {resolution === null ? (
        <WhenMayChange fallback={readOnly()}>{actions()}</WhenMayChange>
      ) : (
        <Text testID="permission-resolution" variant="bodyMedium" style={{ color: theme.colors.onSurfaceVariant }}>
          {t(RESOLUTION[resolution])}
        </Text>
      )}
      {failure ? (
        <View accessible accessibilityRole="alert">
          <Text variant="bodySmall">{t("permission.failed")}</Text>
          <Text variant="bodySmall">{t(failure)}</Text>
        </View>
      ) : null}
    </View>
  );
}
