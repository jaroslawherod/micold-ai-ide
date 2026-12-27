// The shortcut sheet (2174 FR-031, SC-010, contracts/client-ui.md ShortcutSheet): "?" opens it; an
// AppDialog listing every shortcut of the registry with its action and this platform's keys.
import React from "react";
import { View } from "react-native";
import { SHORTCUTS, shortcutKeys } from "../../../platform/shortcuts";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton } from "../../../ui/AppButton";
import { AppDialog } from "../../../ui/AppDialog";
import { AppText } from "../../../ui/AppText";

export interface ShortcutSheetProps {
  visible: boolean;
  onDismiss(): void;
}

export function ShortcutSheet({ visible, onDismiss }: ShortcutSheetProps) {
  const t = useT();
  return (
    <AppDialog
      visible={visible}
      onDismiss={onDismiss}
      testID="shortcut-sheet"
      title={t("shortcuts.title")}
      actions={<AppButton label={t("common.close")} onPress={onDismiss} />}
    >
      <View role="list" style={{ gap: spacing.sm, paddingBottom: spacing.lg }}>
        {SHORTCUTS.map((s) => (
          <View key={s.id} role="listitem" testID={`shortcut-row-${s.id}`} style={{ flexDirection: "row", justifyContent: "space-between", gap: spacing.lg }}>
            <View style={{ flexShrink: 1 }}>
              <AppText>{t(s.label)}</AppText>
            </View>
            <AppText role="code" tone="muted">
              {shortcutKeys(s.id)}
            </AppText>
          </View>
        ))}
      </View>
    </AppDialog>
  );
}
