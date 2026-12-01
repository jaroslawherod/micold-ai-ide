// Renaming a session (#2061 FR-013): the typed name becomes its display name; an empty field clears
// it, back to the session's own label. Cancel renames nothing.
import React, { useEffect, useRef, useState } from "react";
import { Button, Dialog, Portal, Text, TextInput } from "react-native-paper";
import type { DaemonId, SessionId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "./errors";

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
    <Portal>
      <Dialog visible={visible} onDismiss={dismiss} testID="rename-session-dialog" style={{ width: "100%", maxWidth: 560, alignSelf: "center" }}>
        <Dialog.Title>{t("session.rename.title")}</Dialog.Title>
        <Dialog.Content>
          <TextInput
            testID="rename-session-field"
            label={t("session.rename.field")}
            accessibilityLabel={t("session.rename.field")}
            value={name}
            onChangeText={setName}
            onSubmitEditing={confirm}
            disabled={busy}
            autoFocus
          />
          <Text variant="bodySmall">{t("session.rename.hint")}</Text>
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
          <Button onPress={confirm} disabled={busy} accessibilityLabel={t("session.rename.action")}>
            {t("session.rename.action")}
          </Button>
        </Dialog.Actions>
      </Dialog>
    </Portal>
  );
}
