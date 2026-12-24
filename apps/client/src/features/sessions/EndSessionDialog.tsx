// Ending a session asks first (#2061 US1 scenario 6): confirm stops it on its daemon, cancel keeps it.
import React, { useEffect, useRef, useState } from "react";
import { Button, Dialog, Text } from "react-native-paper";
import { AppDialog } from "../../ui/AppDialog";
import type { DaemonId, SessionId } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";

export interface EndSessionDialogProps {
  visible: boolean;
  daemon: DaemonId;
  session: SessionId;
  name: string;
  onDismiss(): void;
  onEnded(): void;
}

export function EndSessionDialog({ visible, daemon, session, name, onDismiss, onEnded }: EndSessionDialogProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const mounted = useRef(true);
  useEffect(
    () => () => {
      mounted.current = false;
    },
    [],
  );
  const dismiss = () => {
    if (!busy) onDismiss();
  };
  const confirm = () => {
    setBusy(true);
    setFailure(null);
    orchestrator.endSession({ daemon, session }).then(
      () => {
        if (!mounted.current) return;
        setBusy(false);
        onEnded();
      },
      (err: unknown) => {
        if (!mounted.current) return;
        setBusy(false);
        setFailure(errorKeyOf(err));
      },
    );
  };
  return (
    <AppDialog visible={visible} onDismiss={dismiss} busy={busy} testID="end-session-dialog">
      <Dialog.Title>{t("session.end.title")}</Dialog.Title>
      <Dialog.Content>
        <Text variant="bodyMedium">{t("session.end.body", { name })}</Text>
        {failure ? (
          <Text accessibilityRole="alert" variant="bodySmall">
            {t(failure)}
          </Text>
        ) : null}
      </Dialog.Content>
      <Dialog.Actions>
        <Button onPress={dismiss} disabled={busy} accessibilityLabel={t("common.cancel")}>
          {t("common.cancel")}
        </Button>
        <Button onPress={confirm} disabled={busy} accessibilityLabel={t("session.end.action")}>
          {t("session.end.action")}
        </Button>
      </Dialog.Actions>
      </AppDialog>
  );
}
