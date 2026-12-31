// The settings of one task (#3247, FR-018), a dialog opened from its card: the approval before a merge and
// whether its worker fixes failed checks and conflicts unasked (#3072). Each is saved as it is changed; a
// viewer reads both and changes none.
// What is inside the dialog is built here: its portal has no translator, API or snapshot.
import React, { useEffect, useRef } from "react";
import { View } from "react-native";
import type { TaskRow } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { useApi } from "../../../platform/api/ApiProvider";
import { useCallerRole, useMayChange } from "../../../platform/api/useMayChange";
import { useReturnFocus } from "../../../platform/returnFocus";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppButton, AppText, SwitchRow } from "../../../ui";
import { AppDialog, AppDialogScroll } from "../../../ui/AppDialog";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { approvalSource } from "../board";
import { useSavedValue } from "../useSavedValue";
import { SettingControl } from "./SettingControl";
import { APPROVAL_NAMES, useApprovalSetting, type ApprovalChoice } from "./useApprovalSetting";

export function TaskSettings({ task, onClose }: { task: TaskRow; onClose(): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const isOwner = useCallerRole() === "owner";
  const mayChange = useMayChange();
  useReturnFocus();

  const held = task.settings?.approval;
  const approval = useApprovalSetting({
    key: { scope: "task-approval", id: task.id },
    stored: held?.choice ?? null,
    fallback: held ? t("coordinatorSettings.default", { value: t(APPROVAL_NAMES[held.default.in_force]) }) : t("coordinatorSettings.default.none"),
    showReason: !isOwner,
    preview: (value) => orchestrator.previewApproval({ kind: "task", task: task.id, value }),
    save: (value, confirm) => orchestrator.setTaskSetting(task.id, { setting: "approval", value }, confirm),
  });

  const coordinatorOn = useSnapshot((s) => s.snapshot?.coordinators?.find((c) => c.id === task.coordinator)?.auto_fix ?? true);
  const autoFix = useSavedValue(`task-auto-fix:${task.id}`, task.auto_fix?.value ?? "default", (value) => orchestrator.setTaskAutoFix(task.id, value));
  const own = autoFix.shown !== "default";
  // The button leaves with its press, so the keyboard goes to the switch once that takes it again.
  const switchRef = useRef<{ focus(): void }>(null);
  const refocus = useRef(false);
  useEffect(() => {
    if (autoFix.busy || !refocus.current) return;
    refocus.current = false;
    switchRef.current?.focus();
  }, [autoFix.busy]);

  return (
    <>
      <AppDialog
        visible
        onDismiss={onClose}
        size="large"
        title={t("task.settings.title", { title: task.title })}
        testID="task-settings-dialog"
        actions={<AppButton label={t("board.close")} onPress={onClose} testID="task-settings-close" />}
      >
        <AppDialogScroll>
          <View style={{ gap: spacing.lg }}>
            {held ? (
              <View style={{ gap: spacing.xs }}>
                <AppText role="bodyStrong" accessibilityRole="header">
                  {t("settings.project.approval.title")}
                </AppText>
                <SettingControl<ApprovalChoice> testID="task-setting-approval" label={t("settings.project.approval.title")} source={[approvalSource(t, held)]} {...approval.control} />
              </View>
            ) : null}
            <View style={{ gap: spacing.xs }}>
              {autoFix.failure ? <AppBanner tone="error" testID={`task-auto-fix-failure-${task.id}`} text={t("settings.saveFailed", { reason: t(autoFix.failure) })} /> : null}
              <SwitchRow
                label={t("coordinator.autoFix.task")}
                accessibilityLabel={t("coordinator.autoFix.taskOf", { title: task.title })}
                caption={t(own ? "coordinator.autoFix.setForTask" : "coordinator.autoFix.followsCoordinator")}
                value={own ? autoFix.shown === "on" : coordinatorOn}
                onChange={(next) => autoFix.change(next ? "on" : "off")}
                disabled={autoFix.busy || !mayChange}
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
                      autoFix.change("default");
                    }}
                    disabled={autoFix.busy}
                    testID={`task-auto-fix-${task.id}-reset`}
                  />
                </View>
              ) : null}
            </View>
          </View>
        </AppDialogScroll>
      </AppDialog>
      {approval.confirm}
    </>
  );
}
