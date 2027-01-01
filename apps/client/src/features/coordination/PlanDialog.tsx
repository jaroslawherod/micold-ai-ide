// A task's recorded plan. The pane holds it, not the card: a card that changes its column is drawn anew,
// also between the press on "Plan" and the answer (#3414).
import React, { useCallback } from "react";
import type { TaskRow } from "@micold/protocol";
import { useT } from "../../i18n/IntlProvider";
import { useApi } from "../../platform/api/ApiProvider";
import { useRead } from "../../platform/api/useRead";
import { AppButton } from "../../ui/AppButton";
import { AppDialog, AppDialogScroll } from "../../ui/AppDialog";
import { AppLoading } from "../../ui/AppLoading";
import { AppText } from "../../ui/AppText";

export function PlanDialog({ task: { id, title }, onDismiss }: { task: TaskRow; onDismiss(): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { value, failure } = useRead(useCallback(() => orchestrator.getTaskPlan(id), [orchestrator, id]));
  const name = t("board.planOf", { title });
  return (
    <AppDialog visible onDismiss={onDismiss} title={name} testID="task-plan-dialog" actions={<AppButton label={t("board.close")} onPress={onDismiss} />}>
      {value ? (
        <AppDialogScroll tabStop maxHeight={420}>
          <AppText selectable testID="task-plan-body">
            {value.body}
          </AppText>
        </AppDialogScroll>
      ) : failure ? (
        <AppText accessibilityRole="alert" role="caption" tone="danger" testID="task-plan-failure">
          {t(failure)}
        </AppText>
      ) : (
        <AppLoading testID="task-plan-loading" label={t("settings.loading", { name })} />
      )}
    </AppDialog>
  );
}
