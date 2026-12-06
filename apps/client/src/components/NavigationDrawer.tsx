// The MD3 standard navigation drawer (2174 FR-021, FR-025, contracts/client-ui.md NavigationDrawer):
// `width` wide (the remembered `drawerWidth`), on the surface-container-low tone with a divider at its
// end edge. `header` (the FAB and the Overview destination) stays put while `children` scroll;
// `footer` sits below them. `onResize` arrives with M4b's resize handle.
import React, { type ReactNode } from "react";
import { ScrollView, StyleSheet, View } from "react-native";
import { useTheme } from "react-native-paper";
import type { AppTheme } from "../theme/buildTheme";
import { spacing } from "../theme/tokens.generated";

export interface NavigationDrawerProps {
  width: number;
  /** The landmark's name. */
  label: string;
  header: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
}

export function NavigationDrawer({ width, label, header, children, footer }: NavigationDrawerProps) {
  const theme = useTheme() as AppTheme;
  return (
    <View
      testID="drawer"
      role="navigation"
      accessibilityLabel={label}
      style={{
        width,
        flexShrink: 0,
        backgroundColor: theme.extraColors.surfaceContainerLow,
        borderEndWidth: StyleSheet.hairlineWidth,
        borderColor: theme.colors.outlineVariant,
      }}
    >
      <View style={{ padding: spacing.md, paddingBottom: spacing.xs, gap: spacing.sm }}>{header}</View>
      <ScrollView testID="drawer-body" style={{ flex: 1 }}>{children}</ScrollView>
      {footer ? <View style={{ padding: spacing.md }}>{footer}</View> : null}
    </View>
  );
}
