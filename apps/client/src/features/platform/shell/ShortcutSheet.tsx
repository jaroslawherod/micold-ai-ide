// The shortcut sheet (2174 FR-031, SC-010, contracts/client-ui.md ShortcutSheet): "?" opens it; an
// AppDialog listing every shortcut of the registry with its action and this platform's keys.
import React from "react";
import { View } from "react-native";
import { Button, Dialog, Text, useTheme } from "react-native-paper";
import { SHORTCUTS, shortcutKeys } from "../../../platform/shortcuts";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppDialog } from "../../../ui/AppDialog";

export interface ShortcutSheetProps {
  visible: boolean;
  onDismiss(): void;
}

export function ShortcutSheet({ visible, onDismiss }: ShortcutSheetProps) {
  const t = useT();
  const theme = useTheme();
  return (
    <AppDialog
      visible={visible}
      onDismiss={onDismiss}
      testID="shortcut-sheet"
      title={t("shortcuts.title")}
      actions={<Button onPress={onDismiss}>{t("common.close")}</Button>}
    >
      <Dialog.Content>
        <View role="list" style={{ gap: spacing.sm }}>
          {SHORTCUTS.map((s) => (
            <View key={s.id} role="listitem" testID={`shortcut-row-${s.id}`} style={{ flexDirection: "row", justifyContent: "space-between", gap: spacing.lg }}>
              <Text variant="bodyMedium" style={{ flexShrink: 1 }}>
                {t(s.label)}
              </Text>
              <Text variant="labelLarge" style={{ color: theme.colors.onSurfaceVariant, fontFamily: "monospace" }}>
                {shortcutKeys(s.id)}
              </Text>
            </View>
          ))}
        </View>
      </Dialog.Content>
    </AppDialog>
  );
}
