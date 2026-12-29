// Whether the worker of one task fixes failed checks and conflicts without asking (#3072 FR-002, FR-003):
// a switch with the value in force, which is the coordinator's until the task has one of its own. A
// viewer sees it and changes nothing.
import React, { useEffect, useRef } from "react";
import { View } from "react-native";
import type { TaskRow } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useMayChange } from "../../platform/api/useMayChange";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import { AppBanner, AppButton, SwitchRow } from "../../ui";
import { useSnapshot } from "../platform/sidebar/SnapshotProvider";
import { useSavedValue } from "./useSavedValue";

export function TaskAutoFix({ task }: { task: TaskRow }) {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const coordinatorOn = useSnapshot((s) => s.snapshot?.coordinators?.find((c) => c.id === task.coordinator)?.auto_fix ?? true);
  const { shown, busy, failure, change } = useSavedValue(`task-auto-fix:${task.id}`, task.auto_fix?.value ?? "default", (value) => orchestrator.setTaskAutoFix(task.id, value));
  const own = shown !== "default";
  // The button leaves with its press, so the keyboard goes to the switch once that takes it again.
  const switchRef = useRef<{ focus(): void }>(null);
  const refocus = useRef(false);
  useEffect(() => {
    if (busy || !refocus.current) return;
    refocus.current = false;
    switchRef.current?.focus();
  }, [busy]);
  return (
    <View style={{ gap: spacing.xs, alignSelf: "stretch" }}>
      {failure ? <AppBanner tone="error" testID={`task-auto-fix-failure-${task.id}`} text={t("settings.saveFailed", { reason: t(failure) })} /> : null}
      <SwitchRow
        muted
        label={t("coordinator.autoFix.task")}
        accessibilityLabel={t("coordinator.autoFix.taskOf", { title: task.title })}
        caption={t(own ? "coordinator.autoFix.setForTask" : "coordinator.autoFix.followsCoordinator")}
        value={own ? shown === "on" : coordinatorOn}
        onChange={(on) => change(on ? "on" : "off")}
        disabled={busy || !mayChange}
        switchRef={switchRef}
        testID={`task-auto-fix-${task.id}`}
      />
      {own && mayChange ? (
        <View style={{ alignItems: "flex-start" }}>
          <AppButton
            label={t("coordinator.autoFix.useCoordinator")}
            accessibilityLabel={t("coordinator.autoFix.useCoordinatorFor", { title: task.title })}
            onPress={() => {
              refocus.current = true;
              change("default");
            }}
            disabled={busy}
            testID={`task-auto-fix-${task.id}-reset`}
          />
        </View>
      ) : null}
    </View>
  );
}
