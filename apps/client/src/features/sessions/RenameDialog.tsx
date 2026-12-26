// Renaming a session (#2061 FR-013): the typed name becomes its display name; an empty field clears
// it, back to the session's own label. Cancel renames nothing.
import React, { useEffect, useRef, useState } from "react";
import { AppButton } from "../../ui/AppButton";
import { AppDialog } from "../../ui/AppDialog";
import { AppText } from "../../ui/AppText";
import { AppTextField } from "../../ui/AppTextField";
import type { DaemonId, SessionId } from "@micold/protocol";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../../platform/api/errors";

export interface RenameDialogProps {
  visible: boolean;
  daemon: DaemonId;
  session: SessionId;
  /** The display name set now, if any: the field starts with it. */
  current: string;
  onDismiss(): void;
  onRenamed(): void;
}

export function RenameDialog({ visible, daemon, session, current, onDismiss, onRenamed }: RenameDialogProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const [name, setName] = useState(current);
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
    const trimmed = name.trim();
    orchestrator.renameSession({ daemon, session }, trimmed === "" ? null : trimmed).then(
      () => {
        if (!mounted.current) return;
        setBusy(false);
        onRenamed();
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
      title={t("session.rename.title")}
      testID="rename-session-dialog"
      actions={
        <>
          <AppButton label={t("common.cancel")} onPress={dismiss} disabled={busy} />
          <AppButton label={t("session.rename.action")} emphasis="primary" onPress={confirm} disabled={busy} />
        </>
      }
    >
      <AppTextField testID="rename-session-field" label={t("session.rename.field")} helper={t("session.rename.hint")} value={name} onChangeText={setName} onSubmitEditing={confirm} disabled={busy} autoFocus />
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
      ) : null}
    </AppDialog>
  );
}
