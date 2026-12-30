// One suggestion, open or marked: a group of rows in its section, under a line (R-CARD-1: no card in a card).
import React, { type ReactNode } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import { AppText } from "../../../ui";
import { spacing } from "../../../theme/tokens.generated";

export function Entry({ testID, title, beside, menu, children }: { testID: string; title: string; beside?: ReactNode; menu?: ReactNode; children: ReactNode }) {
  const { colors } = useTheme();
  return (
    <View testID={testID} style={{ gap: spacing.xs, paddingTop: spacing.sm, borderTopWidth: 1, borderColor: colors.outlineVariant }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        {/* A long command or path wraps beside its owner and menu. */}
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText role="bodyStrong">{title}</AppText>
        </View>
        {beside}
        {menu}
      </View>
      {children}
    </View>
  );
}
