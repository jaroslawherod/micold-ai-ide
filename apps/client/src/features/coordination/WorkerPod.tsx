// Where a worker with a pod of its own stands (#2915 FR-027, FR-029): starting and which attempt, closed
// and kept for its unsaved work, with or without a pod (#2968), not to be reached, or being removed; and why the last start of a task made
// none. Icon and words, in a live region that is there before there is anything to say. A kept pod is
// discarded, or its session started again to save the work, by who may change things; one that cannot be
// reached can only be discarded.
import React, { useState } from "react";
import { View } from "react-native";
import type { LastSizeView, StartEnd, WithoutPod, WorkerLoss, WorkerPodView } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useChangingState, useMayChange } from "../../platform/api/useMayChange";
import { AppBanner } from "../../ui/AppBanner";
import { AppButton } from "../../ui/AppButton";
import { AppText } from "../../ui/AppText";
import { ConfirmDialog } from "../../ui/ConfirmDialog";
import { RelativeTime } from "../../ui/RelativeTime";
import { UnsavedWorkList } from "../../ui/UnsavedWorkList";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { useRequest } from "../../platform/api/useRequest";
import { Mark } from "./Mark";
import { lastSizeMark, podCauseKey, podMark, podSizeText } from "./worker";

/** The state of `pod`, or how the last start of the task `ended`; nothing of a worker that runs. */
export function WorkerPodState({ pod, ended, testID }: { pod?: WorkerPodView | null; ended?: StartEnd | null; testID: string }) {
  const t = useT();
  const last = pod ? lastSizeMark(t, pod) : undefined;
  const mark = last ?? (pod ? podMark(pod) : undefined);
  const because = (cause: string, detail?: string | null) => (detail ? `${t(podCauseKey(cause))} (${detail})` : t(podCauseKey(cause)));
  const state = mark ? ("saysWhy" in mark ? mark.text : t(mark.text, mark.values)) : null;
  const text = state !== null
    ? pod?.cause && !last?.saysWhy
      ? // One that nobody asks for any more says why it did not come back.
        t(pod.without_pod && !pod.without_pod.coming_back ? "coordinator.worker.notBack" : "coordinator.worker.because", { state, cause: because(pod.cause, pod.cause_detail) })
      : state
    : ended && !pod
      ? t(ended.no_room ? "coordinator.worker.noRoom" : "coordinator.worker.startFailed", { cause: because(ended.cause ?? "") })
      : null;
  const failed = !mark && ended && !ended.no_room;
  return (
    // Out of the flow while it is empty, so that it takes no gap.
    <View accessibilityLiveRegion="polite" style={text === null ? { position: "absolute" } : undefined}>
      {text === null ? null : <Mark testID={testID} icon={mark?.icon ?? (failed ? "alert-circle-outline" : "timer-sand")} text={text} {...(failed ? { tone: "danger" as const } : {})} />}
    </View>
  );
}

/** Since when `unit`'s worker has no pod, and how old what is said of its unsaved work is. When it last worked stands with its row. */
function Times({ unit, without }: { unit: string; without: WithoutPod }) {
  const t = useT();
  const times = [
    ["coordinator.worker.withoutPodSince", without.since],
    ["coordinator.worker.unsavedRead", without.checked_at],
  ] as const;
  return (
    <View testID={`without-pod-${unit}`} style={{ flexDirection: "row", flexWrap: "wrap", columnGap: spacing.sm }}>
      {times.map(([text, at]) =>
        at ? (
          <View key={text} style={{ flexDirection: "row", gap: spacing.xs }}>
            <AppText role="caption" tone="muted">
              {t(text)}
            </AppText>
            <RelativeTime at={at * 1000} tone="muted" />
          </View>
        ) : null,
      )}
    </View>
  );
}

/** What a worker that waits for room had, and what going on at it does (#3079): read by a viewer too. */
function LastSize({ unit, last }: { unit: string; last: LastSizeView }) {
  const t = useT();
  const size = last.size ? podSizeText(t, last.size) : null;
  return (
    <View testID={`kept-last-size-${unit}`} style={{ gap: spacing.xs }}>
      {size && last.out_of_memory ? (
        <AppText role="caption" tone="muted" testID={`kept-out-of-memory-${unit}`}>
          {t("coordinator.worker.lastSize.outOfMemory", { size })}
        </AppText>
      ) : null}
      <AppText role="caption" tone="muted">
        {t(size ? "coordinator.worker.lastSize.does" : "coordinator.worker.lastSize.unknown")}
      </AppText>
    </View>
  );
}

/**
 * The worker of `unit`, on the project shown as `project`, that is kept, without a pod or out of reach: what is unsaved, and
 * what to do. The session of a task that is on hold (`held`) cannot be started.
 */
export function KeptPod({ unit, pod, project, held = false }: { unit: string; pod: WorkerPodView; project: string; held?: boolean }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const { busy, failure, run } = useRequest();
  // Its own request: what is said of it stands beside the discard's.
  const choice = useRequest();
  const last = pod.last_size?.stage === "waits" ? pod.last_size : null;
  const offered = last?.can_choose && last.size ? last.size : null;
  const goOn = () => {
    if (!choice.busy) choice.run(() => orchestrator.continueAtLastSize(unit), () => {});
  };
  const choiceFailed = choice.failure ?? (last?.not_stored ? "coordinator.worker.lastSize.notStored" : null);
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
  const starts = (pod.state === "kept" || pod.without_pod != null) && !pod.without_pod?.coming_back && !held;
  return (
    <View testID={`kept-${unit}`} style={{ gap: spacing.xs }}>
      {failure && !asked ? (
        <AppBanner tone="error" testID={`kept-failure-${unit}`} text={t(failure)} />
      ) : null}
      {pod.without_pod ? <Times unit={unit} without={pod.without_pod} /> : null}
      {pod.without_pod && held ? (
        <AppText role="caption" tone="muted" testID={`kept-held-${unit}`}>
          {t("coordinator.worker.onHold")}
        </AppText>
      ) : null}
      {pod.unsaved ? <UnsavedWorkList work={pod.unsaved} testID={`kept-unsaved-${unit}`} /> : null}
      {last ? <LastSize unit={unit} last={last} /> : null}
      {mayChange && choiceFailed && !choice.busy ? <AppBanner tone="error" testID={`kept-choice-failure-${unit}`} text={t(choiceFailed)} /> : null}
      {mayChange && (offered || pod.can_discard || starts) ? (
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: spacing.xs }}>
          {offered ? (
            <AppButton
              testID={`kept-go-on-${unit}`}
              label={t("coordinator.worker.lastSize.goOn", { size: podSizeText(t, offered) })}
              accessibilityLabel={t("coordinator.worker.lastSize.goOnOf", { size: podSizeText(t, offered), project })}
              loading={choice.busy}
              onPress={goOn}
            />
          ) : null}
          {pod.can_discard ? (
            <AppButton testID={`kept-discard-${unit}`} label={t("coordinator.worker.discard")} accessibilityLabel={t("coordinator.worker.discardOf", { project })} onPress={() => discard("")} />
          ) : null}
          {starts ? (
            <AppButton testID={`kept-start-${unit}`} label={t("coordinator.worker.startSession")} accessibilityLabel={t("coordinator.worker.startSessionOf", { project })} onPress={start} />
          ) : null}
        </View>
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
