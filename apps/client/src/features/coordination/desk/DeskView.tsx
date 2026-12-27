// A view of the phone's and the compact desk (#2989 FR-019): Needs you, Board, Workers or Queue in the chat's
// place, scrolled as a whole under its way back.
import React, { type ReactNode } from "react";
import { ScrollView, View } from "react-native";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppButton } from "../../../ui";

export function DeskView({ title, onBack, children }: { title: string; onBack(): void; children: ReactNode }) {
  const t = useT();
  return (
    <View style={{ flex: 1, minHeight: 0 }}>
      <View style={{ alignItems: "flex-start", paddingHorizontal: spacing.sm }}>
        <AppButton icon="arrow-left" testID="desk-view-back" label={t("desk.view.back")} onPress={onBack} />
      </View>
      <ScrollView testID="desk-view" role="group" accessibilityLabel={title} tabIndex={0} style={{ flex: 1, minHeight: 0 }} contentContainerStyle={{ padding: spacing.md }}>
        {children}
      </ScrollView>
    </View>
  );
}
