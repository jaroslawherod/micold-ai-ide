// A titled part of the desk's right column (#2989): a heading, how many there are, and the items.
import React, { type ReactNode } from "react";
import { View } from "react-native";
import { Badge } from "react-native-paper";
import { spacing } from "../../../theme/tokens.generated";
import { AppText } from "../../../ui";

export function Section({ title, count, countTestID, testID, children }: { title: string; count?: number; countTestID?: string; testID: string; children: ReactNode }) {
  return (
    <View testID={testID} role="region" accessibilityLabel={title} style={{ gap: spacing.sm }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <AppText role="heading">{title}</AppText>
        {count ? <Badge testID={countTestID}>{count}</Badge> : null}
      </View>
      {children}
    </View>
  );
}
