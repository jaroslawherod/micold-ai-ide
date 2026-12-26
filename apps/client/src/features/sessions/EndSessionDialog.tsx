// Ending a session asks first (#2061 US1 scenario 6): confirm stops it on its daemon, cancel keeps it.
import React, { useEffect, useRef, useState } from "react";
import { AppButton } from "../../ui/AppButton";
import { AppDialog } from "../../ui/AppDialog";
import { AppText } from "../../ui/AppText";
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
    <AppDialog
      visible={visible}
      size="small"
      onDismiss={dismiss}
      busy={busy}
      title={t("session.end.title")}
      testID="end-session-dialog"
      actions={
        <>
          <AppButton label={t("common.cancel")} onPress={dismiss} disabled={busy} />
          <AppButton label={t("session.end.action")} emphasis="destructive" onPress={confirm} disabled={busy} />
        </>
      }
    >
      <AppText>{t("session.end.body", { name })}</AppText>
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
      ) : null}
    </AppDialog>
  );
}
