// Whether the worker of one task fixes failed checks and conflicts without asking (#3072 FR-002, FR-003):
// the coordinator's value, which it names, or one of its own. A viewer sees it and changes nothing.
import React from "react";
import { View } from "react-native";
import type { TaskRow } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useMayChange } from "../../platform/api/useMayChange";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { AppBanner, AppText } from "../../ui";
import { ChoiceGroup } from "../../ui/ChoiceGroup";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { useSavedValue } from "./useSavedValue";

export function TaskAutoFix({ task }: { task: TaskRow }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const coordinatorOn = useSnapshot((s) => s.snapshot?.coordinators?.find((c) => c.id === task.coordinator)?.auto_fix ?? true);
  const { shown, busy, failure, change } = useSavedValue(`task-auto-fix:${task.id}`, task.auto_fix?.value ?? "default", (value) => orchestrator.setTaskAutoFix(task.id, value));
  return (
    <View style={{ gap: spacing.xs }}>
      {failure ? <AppBanner tone="error" testID={`task-auto-fix-failure-${task.id}`} text={t("settings.saveFailed", { reason: t(failure) })} /> : null}
      <AppText role="caption" tone="muted">
        {t("coordinator.autoFix.task")}
      </AppText>
      <ChoiceGroup
        label={t("coordinator.autoFix.taskOf", { title: task.title })}
        value={shown}
        options={[
          { value: "default", label: t(coordinatorOn ? "coordinator.autoFix.defaultOn" : "coordinator.autoFix.defaultOff") },
          { value: "on", label: t("coordinator.autoFix.on") },
          { value: "off", label: t("coordinator.autoFix.off") },
        ]}
        onChange={change}
        disabled={busy || !mayChange}
        testID={`task-auto-fix-${task.id}`}
        optionTestIDPrefix={`task-auto-fix-${task.id}-`}
      />
    </View>
  );
}
