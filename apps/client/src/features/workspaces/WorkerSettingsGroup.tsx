// How the workers of a project run, beside the project's other groups (#2996 FR-031, FR-032): the value of each
// setting with where it comes from and the administrator's limits, then every change, the newest first. A change
// whose value is still in force is taken back in place, with no second step. Nothing here is saved with the
// project: a coordinator proposes a value and the user confirms it in the chat. The feed says when to read again.
import React, { useCallback, useEffect, useRef, useState } from "react";
import { View } from "react-native";
import type { RevertOutcome, WorkerChangeRow, WorkerSettingRow, WorkerSettingsView } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { errorKeyOf } from "../../platform/api/errors";
import { useMayChange } from "../../platform/api/useMayChange";
import { useRequest } from "../../platform/api/useRequest";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { useShown } from "../../platform/shown";
import { spacing } from "../../theme/tokens.generated";
import { AppBanner, AppButton, AppLoading, AppPill, AppText, type PillTone } from "../../ui";
import { RelativeTime } from "../../ui/RelativeTime";
import { Folded, PlainText } from "../coordination/SettingText";
import { isLong, isText, reasonText, revertText, runText, settingName, valueText } from "../coordination/workerTuning";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";

const SOURCES: Record<NonNullable<WorkerSettingRow["source"]>, MessageId> = {
  template: "workerSettings.source.template",
  default: "workerSettings.source.default",
  chosen_at_start: "workerSettings.source.chosenAtStart",
  project: "workerSettings.source.project",
  memory_limit: "workerSettings.source.memoryLimit",
  cluster: "workerSettings.source.cluster",
};
const MARKS: Record<NonNullable<WorkerSettingRow["mark"]>, MessageId> = {
  cut_to_limit: "workerSettings.mark.cutToLimit",
  cut_to_memory_limit: "workerSettings.mark.cutToMemoryLimit",
  above_limit: "workerSettings.mark.aboveLimit",
  not_in_effect: "workerSettings.mark.notInEffect",
};

/**
 * What the server has of `project`, read again after each word of the feed; older pages stay loaded. One that
 * could not be read is asked for again when its place is shown again (#3109 FR-007).
 */
function useWorkerSettings(project: string) {
  const { orchestrator } = useApi();
  const revision = useSnapshot((s) => s.snapshot?.workerSettings?.find((m) => m.project === project)?.revision);
  const [view, setView] = useState<WorkerSettingsView | null>(null);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const shown = useRef(0);
  const asked = useRef(0);
  /** The last read failed, and none runs since. */
  const failed = useRef(false);
  const read = useCallback(
    async (atLeast: number) => {
      const turn = ++asked.current;
      failed.current = false;
      try {
        let next = await orchestrator.workerSettings(project);
        while (next.more_changes && next.changes.length < atLeast) {
          const older = await orchestrator.workerSettings(project, next.changes.at(-1)!.id);
          next = { ...next, changes: [...next.changes, ...older.changes], more_changes: older.more_changes };
        }
        if (turn !== asked.current) return;
        shown.current = next.changes.length;
        setView(next);
        setFailure(null);
      } catch (err) {
        if (turn !== asked.current) return;
        failed.current = true;
        setFailure(errorKeyOf(err));
      }
    },
    [orchestrator, project],
  );
  useEffect(() => {
    void read(shown.current);
    return () => {
      asked.current += 1;
    };
  }, [read, revision]);
  const visible = useShown();
  useEffect(() => {
    if (visible && failed.current) void read(shown.current);
  }, [visible, read]);
  return { view, revision, failure, reload: () => void read(shown.current), older: () => void read(shown.current + 1) };
}

export function WorkerSettingsGroup({ project }: { project: string }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const { view, revision, failure, reload, older } = useWorkerSettings(project);
  const open = useSnapshot((s) => (s.snapshot?.questions ?? []).filter((q) => q.proposal?.project === project && (q.proposal.state === "open" || q.proposal.state === "applying")).length);
  const { busy, failure: refused, run } = useRequest();
  // The change that was last taken back, and what came of it: said at its row. An unclear outcome holds until
  // the feed has a word of a later state, `revision`.
  const [last, setLast] = useState<{ change: string; outcome?: RevertOutcome; revision?: string | undefined } | null>(null);
  const now = useRef(revision);
  useEffect(() => {
    now.current = revision;
  }, [revision]);
  const outcome = last?.outcome?.outcome === "settling" && last.revision !== revision ? undefined : last?.outcome;
  const revert = (change: string) => {
    setLast({ change });
    run(
      () => orchestrator.revertWorkerChange(change),
      (outcome) => {
        setLast({ change, outcome, revision: now.current });
        reload();
      },
    );
  };
  return (
    <View style={{ gap: spacing.md }}>
      {failure ? <AppBanner tone="error" testID="worker-settings-failed" text={t("workerSettings.loadFailed", { reason: t(failure) })} action={{ label: t("workerSettings.retry"), onPress: reload, testID: "worker-settings-retry" }} /> : null}
      {view === null && !failure ? <AppLoading testID="worker-settings-loading" label={t("workerSettings.loading")} /> : null}
      {view?.settings.map((s) => <Setting key={s.setting} row={s} />)}
      {open > 0 ? <AppText testID="worker-proposals-open">{t("workerSettings.open", { count: open })}</AppText> : null}
      {view ? (
        <>
          <AppText role="bodyStrong" accessibilityRole="header">
            {t("workerSettings.changes")}
          </AppText>
          {view.changes.length === 0 ? (
            <AppText tone="muted" testID="worker-changes-empty">
              {t("workerSettings.changes.empty")}
            </AppText>
          ) : null}
          {view.changes.map((c) => (
            <Change key={c.id} row={c} busy={busy} working={busy && last?.change === c.id} onRevert={mayChange && c.in_force && !(last?.change === c.id && outcome?.outcome === "reverted") ? () => revert(c.id) : undefined}>
              {last?.change === c.id && outcome ? (
                <View accessibilityLiveRegion="polite">
                  <AppText testID="worker-revert-outcome">{revertText(t, outcome)}</AppText>
                </View>
              ) : null}
              {last?.change === c.id && refused ? (
                <View accessibilityRole="alert">
                  <AppText role="caption" tone="danger" testID="worker-revert-failure">
                    {t(refused)}
                  </AppText>
                </View>
              ) : null}
            </Change>
          ))}
          {view.more_changes ? (
            <View style={{ alignItems: "flex-start" }}>
              <AppButton label={t("workerSettings.changes.older")} testID="worker-changes-older" onPress={older} />
            </View>
          ) : null}
        </>
      ) : null}
    </View>
  );
}

const line = { flexDirection: "row", flexWrap: "wrap", alignItems: "center", columnGap: spacing.sm, rowGap: spacing.xs } as const;

function Setting({ row: s }: { row: WorkerSettingRow }) {
  const t = useT();
  const tone: PillTone = s.mark && s.mark !== "not_in_effect" ? "warning" : "neutral";
  const about = [
    ...(s.source ? [t(SOURCES[s.source])] : []),
    ...(s.allowed ? [t("workerSettings.allowed", { min: valueText(t, s.setting, s.allowed.min), max: valueText(t, s.setting, s.allowed.max) })] : []),
  ].join(" · ");
  // Of a text or a variable a word stands for the value only where the value itself cannot: without a source,
  // and for one that no worker can get.
  const none = isText(s.setting) && s.value === "none" && (s.mark === "not_in_effect" || s.source === "cluster");
  const value = none ? null : s.value;
  const unread = isText(s.setting) && !s.source;
  const name = settingName(t, s.setting);
  return (
    <View testID={`worker-setting-${s.setting}`}>
      <View style={line}>
        <AppText role="bodyStrong">{name}</AppText>
        <AppText>{unread ? t(s.value === "unavailable" ? "workerTuning.value.unavailable" : "workerTuning.value.unknown") : valueText(t, s.setting, value)}</AppText>
        {s.mark ? <AppPill label={t(MARKS[s.mark])} tone={tone} /> : null}
      </View>
      {about ? (
        <AppText role="caption" tone="muted">
          {about}
        </AppText>
      ) : null}
      {s.because ? (
        <AppText role="caption" tone="muted">
          {t("workerSettings.because", { why: reasonText(t, s.because) })}
        </AppText>
      ) : null}
      {s.script ? (
        <AppText role="caption" tone={s.script.result === "ok" ? "muted" : "danger"}>
          {t("workerSettings.script.last", { how: runText(t, s.script) })}
        </AppText>
      ) : null}
      {s.script?.tail.trim() ? (
        <Folded label={t("workerSettings.script.output")}>
          <PlainText testID={`worker-setting-output-${s.setting}`} text={s.script.tail} />
        </Folded>
      ) : null}
      {!unread && isLong(s.setting, value) ? (
        <Folded label={t("workerSettings.text")} spoken={t("workerSettings.text.of", { name })}>
          <PlainText testID={`worker-setting-text-${s.setting}`} text={value} />
        </Folded>
      ) : null}
    </View>
  );
}

/** One change; `onRevert` when it can be taken back. */
function Change({ row: c, busy, working, onRevert, children }: { row: WorkerChangeRow; busy: boolean; working: boolean; onRevert?: (() => void) | undefined; children: React.ReactNode }) {
  const t = useT();
  const coordinator = useSnapshot((s) => s.snapshot?.coordinators?.find((x) => x.id === c.coordinator)?.name);
  const values = { setting: settingName(t, c.setting), from: valueText(t, c.setting, c.old_value), to: valueText(t, c.setting, c.new_value) };
  const spoken = t("workerSettings.change.spoken", values);
  return (
    <View testID={`worker-change-${c.id}`} role="group" accessibilityLabel={spoken} style={{ gap: spacing.xs }}>
      <View style={line}>
        <AppText accessibilityLabel={spoken}>{t("workerSettings.change", values)}</AppText>
        {c.in_force ? <AppPill label={t("workerSettings.change.inForce")} tone="success" /> : null}
      </View>
      <View style={line}>
        <AppText role="caption" tone="muted">
          {c.reverts ? t("workerSettings.change.reverted", { name: c.by }) : t("workerSettings.change.confirmed", { coordinator: coordinator ?? t("workerSettings.change.coordinatorGone"), name: c.by })}
        </AppText>
        <RelativeTime at={c.at * 1000} testID={`worker-change-time-${c.id}`} />
      </View>
      {/* The reason of a revert is the server's own words: the line above says it. */}
      {c.reverts ? null : <AppText>{c.reason}</AppText>}
      {isLong(c.setting, c.old_value) || isLong(c.setting, c.new_value) ? (
        <Folded label={t("workerSettings.change.texts")} spoken={t("workerSettings.change.texts.of", { change: spoken })}>
          {typeof c.old_value === "string" ? <Side label={t("workerSettings.change.before")} text={c.old_value} testID={`worker-change-old-${c.id}`} /> : null}
          {typeof c.new_value === "string" ? <Side label={t("workerSettings.change.after")} text={c.new_value} testID={`worker-change-new-${c.id}`} /> : null}
        </Folded>
      ) : null}
      {onRevert ? (
        <View style={{ alignItems: "flex-start" }}>
          <AppButton label={t("workerSettings.revert")} accessibilityLabel={t("workerSettings.revert.of", { change: spoken })} disabled={busy} loading={working} testID={`worker-revert-${c.id}`} onPress={onRevert} />
        </View>
      ) : null}
      {children}
    </View>
  );
}

const Side = ({ label, text, testID }: { label: string; text: string; testID: string }) => (
  <View>
    <AppText role="caption" tone="muted">
      {label}
    </AppText>
    <PlainText testID={testID} text={text} />
  </View>
);
