// Choosing Bypass asks first and says what it does (#2206 FR-010, 942 FR-014): the New session dialog
// and the session view's mode chip both show this before Bypass is sent. Cancel, or Escape, leaves the mode as it was.
import React from "react";
import { Button, Dialog, Text } from "react-native-paper";
import { AppDialog } from "../../components/AppDialog";
import { useT } from "../../i18n/IntlProvider";

export function BypassConfirmDialog({ onConfirm, onCancel }: { onConfirm(): void; onCancel(): void }) {
  const t = useT();
  return (
    <AppDialog visible onDismiss={onCancel} testID="bypass-confirm">
      <Dialog.Title>{t("mode.bypassTitle")}</Dialog.Title>
      <Dialog.Content>
        <Text variant="bodyMedium">{t("mode.bypassBody")}</Text>
      </Dialog.Content>
      <Dialog.Actions>
        <Button testID="bypass-cancel" onPress={onCancel} accessibilityLabel={t("common.cancel")}>
          {t("common.cancel")}
        </Button>
        <Button testID="bypass-confirm-use" onPress={onConfirm} accessibilityLabel={t("mode.bypassConfirm")}>
          {t("mode.bypassConfirm")}
        </Button>
      </Dialog.Actions>
    </AppDialog>
  );
}
