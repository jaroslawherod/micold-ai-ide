// Choosing Bypass asks first and says what it does (#2206 FR-010, 942 FR-014): the New session dialog
// and the session view's mode chip both show this before Bypass is sent. Cancel, or Escape, leaves the mode as it was.
import React from "react";
import { AppButton } from "../../ui/AppButton";
import { AppDialog } from "../../ui/AppDialog";
import { AppText } from "../../ui/AppText";
import { useT } from "../../i18n/IntlProvider";

export function BypassConfirmDialog({ onConfirm, onCancel }: { onConfirm(): void; onCancel(): void }) {
  const t = useT();
  return (
    <AppDialog
      visible
      size="small"
      onDismiss={onCancel}
      title={t("mode.bypassTitle")}
      testID="bypass-confirm"
      actions={
        <>
          <AppButton testID="bypass-cancel" label={t("common.cancel")} onPress={onCancel} />
          <AppButton testID="bypass-confirm-use" label={t("mode.bypassConfirm")} emphasis="primary" onPress={onConfirm} />
        </>
      }
    >
      <AppText>{t("mode.bypassBody")}</AppText>
    </AppDialog>
  );
}
