// The decision about one item in REVIEW/SHIP (#2814 US4, FR-041, FR-042): approve it, ask for changes, or
// reject it. The commits it shows are the ones it sends: it keeps those it opened with, and when the
// pull requests change meanwhile it says so and sends nothing until the user has looked at the new ones.
// It stays open when the item leaves the phase, so that a written note can still be copied.
import React, { useState } from "react";
import { Linking, View } from "react-native";
import type { TaskDecision, TaskRow } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useCallerRole } from "../../platform/api/useMayChange";
import { AppButton } from "../../ui/AppButton";
import { AppDialog } from "../../ui/AppDialog";
import { AppSpan } from "../../ui/AppSpan";
import { AppText } from "../../ui/AppText";
import { AppTextField } from "../../ui/AppTextField";
import { ChoiceGroup } from "../../ui/ChoiceGroup";
import type { MessageId } from "../../i18n/catalog";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { ReviewTaskIcon, useReviewTask } from "../review/ReviewTaskButton";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { approvalObstacle, headsOf, mayDecide, NOTE_MAX_BYTES, openPrs } from "./board";
import { prLabel } from "./child";
import { projectLabel } from "./coordinatorCauseKey";
import { useItemText } from "./useItemText";

/** What the user pressed on the item. A rejection asks how it ends. */
export type DecisionAsk = "approve" | "changes" | "reject";

const WORDS: Record<DecisionAsk, { title: MessageId; hint: MessageId; submit: MessageId }> = {
  approve: { title: "decision.approve.title", hint: "decision.approve.hint", submit: "decision.approve.submit" },
  changes: { title: "decision.changes.title", hint: "decision.changes.hint", submit: "decision.changes.submit" },
  reject: { title: "decision.reject.title", hint: "decision.reject.hint", submit: "decision.reject.submit" },
};

const ENDS = [
  { value: "reject_close", label: "decision.reject.close" },
  { value: "reject_todo", label: "decision.reject.todo" },
] as const satisfies readonly { value: TaskDecision; label: MessageId }[];

type End = (typeof ENDS)[number]["value"];

/** `noReview`: opened from the task's review itself, which needs no way to it. */
export function DecisionDialog({ task: opened, ask, onDismiss, noReview = false }: { task: TaskRow; ask: DecisionAsk; onDismiss(): void; noReview?: boolean }) {
  const t = useT();
  const { orchestrator } = useApi();
  const owner = useCallerRole() === "owner";
  const { busy, failure, run } = useRequest();
  const snapshot = useSnapshot((s) => s.snapshot);
  const textOf = useItemText();
  const review = useReviewTask({ task: opened.id, onOpen: onDismiss });
  const task = snapshot?.tasks?.find((x) => x.id === opened.id);
  const live = task ? openPrs(snapshot, task) : [];
  const [shown, setShown] = useState(live);
  const [end, setEnd] = useState<End>("reject_close");
  const [text, setText] = useState("");
  const note = text.trim();
  const tooLong = new TextEncoder().encode(note).length > NOTE_MAX_BYTES;
  const heads = headsOf(shown);
  // The user's own decision moves the item before its answer is here: that is no news to them.
  const gone = !busy && !(task && mayDecide(task, ask === "reject"));
  const stale = !busy && !gone && JSON.stringify(headsOf(live)) !== JSON.stringify(heads);
  const decided = gone && task ? textOf(task).decision : null;
  const obstacle = ask === "approve" ? approvalObstacle(owner, shown) : null;
  const ready = ask === "approve" ? obstacle === null : note !== "" && !tooLong;
  const submit = () => {
    const decision: TaskDecision = ask === "approve" ? "approve" : ask === "changes" ? "request_changes" : end;
    run(() => orchestrator.decideTask(opened.id, decision, heads, ask === "approve" ? undefined : note), onDismiss);
  };
  const words = WORDS[ask];
  return (
    <AppDialog
      visible
      onDismiss={onDismiss}
      busy={busy}
      title={t(words.title, { title: opened.title })}
      testID="decision-dialog"
      actions={
        <>
          <AppButton testID="decision-cancel" label={t("decision.cancel")} onPress={onDismiss} disabled={busy} />
          <AppButton testID="decision-submit" label={t(words.submit)} emphasis={ask === "reject" ? "destructive" : "primary"} onPress={submit} disabled={busy || gone || stale || !ready} />
        </>
      }
    >
      <AppText>{t(words.hint)}</AppText>
      {shown.map((p) => {
        const name = prLabel(projectLabel(p.project, snapshot?.projects), p.repository, p.number);
        const line = t("decision.head", { pr: name, commit: (p.head_full ?? "").slice(0, 12) });
        const url = p.url;
        const testID = `decision-head-${p.repository}-${p.number}`;
        return (
          <AppText key={p.key} role="caption" testID={url ? undefined : testID}>
            {url ? (
              <AppSpan testID={testID} link={{ onPress: () => void Linking.openURL(url) }}>
                {line}
              </AppSpan>
            ) : (
              line
            )}
          </AppText>
        );
      })}
      {review && !noReview ? <ReviewTaskIcon {...review} /> : null}
      {stale ? (
        <View style={{ gap: spacing.xs, alignItems: "flex-start" }}>
          <AppText role="caption" tone="danger" accessibilityRole="alert" testID="decision-stale">
            {t("refusal.decision.headsChanged")}
          </AppText>
          <AppButton compact testID="decision-refresh" label={t("decision.refresh")} onPress={() => setShown(live)} />
        </View>
      ) : null}
      {obstacle && !gone && !stale ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID="decision-why">
          {t(obstacle)}
        </AppText>
      ) : null}
      {ask === "reject" ? (
        <ChoiceGroup<End>
          label={t("decision.reject.end")}
          value={end}
          options={ENDS.map((e) => ({ value: e.value, label: t(e.label) }))}
          onChange={setEnd}
          testID="decision-end"
          optionTestIDPrefix="decision-end-"
        />
      ) : null}
      {ask === "approve" ? null : (
        <AppTextField
          dense
          multiline
          numberOfLines={4}
          label={t("decision.note")}
          testID="decision-note"
          noteTestID="decision-note-hint"
          value={text}
          onChangeText={setText}
          error={tooLong ? t("decision.noteTooLong") : undefined}
          helper={t("decision.noteHint")}
          disabled={busy}
        />
      )}
      {gone ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID="decision-gone">
          {[t(task?.hold ? "refusal.hold.onHold" : task?.phase === "review_ship" ? "refusal.decision.alreadyDecided" : "refusal.decision.notInReview"), decided].filter(Boolean).join(" ")}
        </AppText>
      ) : null}
      {failure && !gone ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert" testID="decision-failure">
          {t(failure)}
        </AppText>
      ) : null}
    </AppDialog>
  );
}
