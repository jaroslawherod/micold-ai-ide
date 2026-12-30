// Feedback on a task's changes (#3178): the overall note, sent with the line comments to the task's
// worker; "Request changes" in CI and REVIEW/SHIP, which returns the item to IMPLEMENT, and the
// owner's "Approve" in REVIEW/SHIP. Whether it was sent, or why not, is said here.
import React, { useState } from "react";
import { View } from "react-native";
import { useApi } from "../../platform/api/ApiProvider";
import { useRequest } from "../../platform/api/useRequest";
import { useCallerRole } from "../../platform/api/useMayChange";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { AppButton, AppText } from "../../ui";
import { AppTextField } from "../../ui/AppTextField";
import { approvalObstacle, headsOf, mayDecide, openPrs } from "../coordination/board";
import { DecisionDialog } from "../coordination/DecisionDialog";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { commentsOf } from "./ReviewBar";
import type { Review } from "./useReview";

/** Refusals whose general words are about something else. */
const WORDS: Partial<Record<MessageId, MessageId>> = { "refusal.offline": "review.task.offline", "refusal.question.tooLarge": "review.task.tooLong" };

/** `pr`: the pull request of the worktree's branch, whose drafts go along. */
export function TaskFeedbackBar({ task: id, review, pr }: { task: string; review: Review; pr?: number }) {
  const t = useT();
  const { orchestrator } = useApi();
  const isOwner = useCallerRole() === "owner";
  const snapshot = useSnapshot((s) => s.snapshot);
  const { busy, failure, run, clear } = useRequest();
  const [note, setNote] = useState("");
  const [sent, setSent] = useState<MessageId | null>(null);
  const [approving, setApproving] = useState(false);
  const task = snapshot?.tasks?.find((x) => x.id === id);
  if (!task) return null;
  const entry = review.state.kind === "ready" ? review.state.entry : undefined;
  const drafts = (of: number | undefined) => (entry ? commentsOf(entry, of).filter((c) => c.status === "draft").length : 0);
  const requested = pr === undefined ? 0 : drafts(pr);
  const count = drafts(undefined) + requested;
  const text = note.trim();
  const nothing = text === "" && count === 0;
  // Until the comments are read it is not known what there is to send; a note alone goes out when
  // they cannot be read.
  const loading = review.state.kind === "loading";
  const off = busy || loading || nothing;
  // In CI the item is not in REVIEW/SHIP yet, and changes may still be asked for.
  const mayRequest = task.phase === "ci" ? !task.hold : mayDecide(task);
  const send = (requestChanges: boolean) => {
    setSent(null);
    run(
      () =>
        orchestrator.sendTaskFeedback(id, {
          ...(text === "" ? {} : { note: text }),
          requestChanges,
          withComments: count > 0,
          ...(requested > 0 ? { pr } : {}),
          ...(requestChanges ? { heads: headsOf(openPrs(snapshot, task)) } : {}),
        }),
      () => {
        setNote("");
        setSent(requestChanges ? "review.task.changesSent" : "review.task.sent");
        review.refresh();
      },
    );
  };
  const approvable = isOwner && task.phase === "review_ship" && mayDecide(task);
  return (
    <View testID="task-feedback" style={{ gap: spacing.xs }}>
      <AppTextField
        dense
        multiline
        numberOfLines={3}
        label={t("review.task.note")}
        testID="task-feedback-note"
        value={note}
        onChangeText={(value) => {
          setNote(value);
          setSent(null);
          clear();
        }}
        disabled={busy}
      />
      <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: spacing.sm }}>
        {approvable ? <AppButton testID="task-feedback-approve" label={t("review.task.approve")} disabled={busy || approvalObstacle(isOwner, openPrs(snapshot, task)) !== null} onPress={() => setApproving(true)} /> : null}
        {mayRequest ? <AppButton testID="task-feedback-changes" label={t("review.task.requestChanges")} disabled={off} onPress={() => send(true)} /> : null}
        <AppButton emphasis="primary" testID="task-feedback-send" label={t("review.task.send")} disabled={off} onPress={() => send(false)} />
      </View>
      {nothing && !loading && !sent ? (
        <AppText role="caption" tone="muted" testID="task-feedback-empty">
          {t("review.task.empty")}
        </AppText>
      ) : null}
      {sent ? (
        <AppText live role="caption" tone="muted" testID="task-feedback-sent">
          {t(sent)}
        </AppText>
      ) : null}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID="task-feedback-failure">
          {t(WORDS[failure] ?? failure)}
        </AppText>
      ) : null}
      {approving ? <DecisionDialog noReview task={task} ask="approve" onDismiss={() => setApproving(false)} /> : null}
    </View>
  );
}
