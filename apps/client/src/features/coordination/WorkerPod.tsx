// Where a worker with a pod of its own stands (#2915 FR-027, FR-029): starting and which attempt, closed
// and kept for its unsaved work, not to be reached, or being removed; and why the last start of a task made
// none. Icon and words, in a live region that is there before there is anything to say. A kept pod is
// discarded, or its session started again to save the work, by who may change things; one that cannot be
// reached can only be discarded.
import React, { useState } from "react";
import { View } from "react-native";
import { Button, Text, useTheme } from "react-native-paper";
import type { StartEnd, WorkerLoss, WorkerPodView } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useChangingState, useMayChange } from "../../platform/api/useMayChange";
import { ConfirmDialog } from "../../ui/ConfirmDialog";
import { UnsavedWorkList } from "../../ui/UnsavedWorkList";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { Mark } from "./Mark";
import { podCauseKey, podMark } from "./worker";

/** The state of `pod`, or how the last start of the task `ended`; nothing of a worker that runs. */
export function WorkerPodState({ pod, ended, testID }: { pod?: WorkerPodView | null; ended?: StartEnd | null; testID: string }) {
  const t = useT();
  const theme = useTheme();
  const mark = pod ? podMark(pod) : undefined;
  const because = (cause: string, detail?: string | null) => (detail ? `${t(podCauseKey(cause))} (${detail})` : t(podCauseKey(cause)));
  const text = mark
    ? pod?.cause
      ? t("coordinator.worker.because", { state: t(mark.text, mark.values), cause: because(pod.cause, pod.cause_detail) })
      : t(mark.text, mark.values)
    : ended && !pod
      ? t(ended.no_room ? "coordinator.worker.noRoom" : "coordinator.worker.startFailed", { cause: because(ended.cause ?? "") })
      : null;
  const failed = !mark && ended && !ended.no_room;
  return (
    // Out of the flow while it is empty, so that it takes no gap.
    <View accessibilityLiveRegion="polite" style={text === null ? { position: "absolute" } : undefined}>
      {text === null ? null : <Mark testID={testID} icon={mark?.icon ?? (failed ? "alert-circle-outline" : "timer-sand")} text={text} {...(failed ? { colour: theme.colors.error } : {})} />}
    </View>
  );
}

/** The kept or unreachable pod of `unit`, a worker on the project shown as `project`: what is unsaved, and what to do. */
export function KeptPod({ unit, pod, project }: { unit: string; pod: WorkerPodView; project: string }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const { busy, failure, run } = useRequest();
  // What the user is asked about: once more, with the new list, when it changed meanwhile.
  const [asked, setAsked] = useChangingState<WorkerLoss | null>(null);
  const [changed, setChanged] = useState(false);
  const discard = (seen: string) => {
    if (busy) return;
    run(
      () => orchestrator.discardWorkerPod(unit, seen),
      (answer) => {
        setChanged(answer.outcome === "loss" && seen !== "");
        setAsked(answer.outcome === "loss" ? (answer.workers[0] ?? null) : null);
      },
    );
  };
  const start = () => {
    if (!busy) run(() => orchestrator.startWorkerSession(unit), () => {});
  };
  return (
    <View testID={`kept-${unit}`} style={{ gap: spacing.xs }}>
      {pod.unsaved ? <UnsavedWorkList work={pod.unsaved} testID={`kept-unsaved-${unit}`} /> : null}
      {mayChange && pod.can_discard ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
          {pod.state === "kept" ? (
            <Button mode="outlined" compact testID={`kept-start-${unit}`} accessibilityLabel={t("coordinator.worker.startSessionOf", { project })} onPress={start}>
              {t("coordinator.worker.startSession")}
            </Button>
          ) : null}
          <Button mode="outlined" compact testID={`kept-discard-${unit}`} accessibilityLabel={t("coordinator.worker.discardOf", { project })} onPress={() => discard("")}>
            {t("coordinator.worker.discard")}
          </Button>
        </View>
      ) : null}
      {failure && !asked ? (
        <Text accessibilityRole="alert" variant="bodySmall" testID={`kept-failure-${unit}`}>
          {t(failure)}
        </Text>
      ) : null}
      {asked ? (
        <ConfirmDialog
          testID="discard-worker-dialog"
          title={t("coordinator.worker.discardTitle")}
          body={t("coordinator.worker.discardBody", { project, branch: asked.branch })}
          notice={changed ? t("coordinator.worker.changed") : null}
          confirmLabel={t("coordinator.worker.discardConfirm")}
          destructive
          cancelLabel={t("common.cancel")}
          busy={busy}
          failure={failure ? t(failure) : null}
          onDismiss={() => setAsked(null)}
          onConfirm={() => discard(asked.digest)}
        >
          <UnsavedWorkList work={asked.unsaved} />
        </ConfirmDialog>
      ) : null}
    </View>
  );
}
