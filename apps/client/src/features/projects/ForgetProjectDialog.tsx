// Forgetting a project asks first (#2061 US2 scenario 4) and says what happens: it leaves the list,
// its running sessions stop (as on the desktop), and no file on disk is removed.
import React from "react";
import { Button, Dialog, Portal, Text } from "react-native-paper";
import type { Project } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import { useRequest } from "./useRequest";

export function ForgetProjectDialog({ project, onDismiss, onForgotten }: { project: Project; onDismiss(): void; onForgotten(): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run } = useRequest();
  const dismiss = () => {
    if (!busy) onDismiss();
  };
  const confirm = () => run(() => orchestrator.forgetProject(project.daemonId, project.id), onForgotten);
  return (
    <Portal>
      <Dialog visible onDismiss={dismiss} testID="forget-project-dialog" style={{ width: "100%", maxWidth: 560, alignSelf: "center" }}>
        <Dialog.Title>{t("project.forget.title")}</Dialog.Title>
        <Dialog.Content>
          <Text variant="bodyMedium">{t(project.clone ? "project.forget.cloneBody" : "project.forget.body", { name: project.name })}</Text>
          {failure ? (
            <Text accessibilityRole="alert" variant="bodySmall">
              {t(failure)}
            </Text>
          ) : null}
        </Dialog.Content>
        <Dialog.Actions>
          <Button testID="forget-project-cancel" onPress={dismiss} disabled={busy} accessibilityLabel={t("common.cancel")}>
            {t("common.cancel")}
          </Button>
          <Button onPress={confirm} disabled={busy} accessibilityLabel={t("project.forget.action")}>
            {t("project.forget.action")}
          </Button>
        </Dialog.Actions>
      </Dialog>
    </Portal>
  );
}
