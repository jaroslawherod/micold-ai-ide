// Forgetting a project asks first (#2061 US2 scenario 4) and says what happens: it leaves the list,
// its running sessions stop, and no file on disk is removed.
import React from "react";
import { AppButton } from "../../ui/AppButton";
import { AppDialog } from "../../ui/AppDialog";
import { AppText } from "../../ui/AppText";
import type { Project } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import { useRequest } from "../../platform/api/useRequest";

export function ForgetProjectDialog({ project, onDismiss, onForgotten }: { project: Project; onDismiss(): void; onForgotten(): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run } = useRequest();
  const dismiss = () => {
    if (!busy) onDismiss();
  };
  const confirm = () => run(() => orchestrator.forgetProject(project.daemonId, project.id), onForgotten);
  return (
    <AppDialog
      visible
      size="small"
      onDismiss={dismiss}
      busy={busy}
      title={t("project.forget.title")}
      testID="forget-project-dialog"
      actions={
        <>
          <AppButton testID="forget-project-cancel" label={t("common.cancel")} onPress={dismiss} disabled={busy} />
          <AppButton label={t("common.forget")} emphasis="destructive" onPress={confirm} disabled={busy} />
        </>
      }
    >
      <AppText>{t(project.clone ? "project.forget.cloneBody" : "project.forget.body", { name: project.name })}</AppText>
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
      ) : null}
    </AppDialog>
  );
}
