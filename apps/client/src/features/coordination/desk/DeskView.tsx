// A view of the phone's and the compact desk (#2989 FR-019): Needs you, Board, Workers or Queue in the chat's
// place, scrolled as a whole. The top bar names it and holds the way back (3069 FR-005).
import React, { type ReactNode } from "react";
import { ScrollView } from "react-native";
import { spacing } from "../../../theme/tokens.generated";

export function DeskView({ title, children }: { title: string; children: ReactNode }) {
  return (
    <ScrollView testID="desk-view" role="group" accessibilityLabel={title} tabIndex={0} style={{ flex: 1, minHeight: 0 }} contentContainerStyle={{ padding: spacing.md }}>
      {children}
    </ScrollView>
  );
}
