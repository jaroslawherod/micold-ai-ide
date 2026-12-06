// The MD3 small top app bar (2174 FR-007, FR-041, contracts/client-ui.md TopAppBar): the navigation
// icon, the title, then the trailing actions, 48 px tall. When content scrolls under it, it takes the
// surface-container tone. A plain row, not Paper's Appbar.Header: that one sizes itself to MD3's
// 64 px and rewrites its children's colours and spacing, which the 48 px bar and IconAction do not want.
import React, { type ReactNode, type Ref } from "react";
import { View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { AppTheme } from "../theme/buildTheme";
import { spacing } from "../theme/tokens.generated";
import { IconAction } from "./IconAction";

export interface TopAppBarProps {
  navigation: { label: string; onPress(): void; expanded?: boolean; ref?: Ref<React.ComponentRef<typeof View>> };
  title: string;
  /** The trailing actions. */
  children?: ReactNode;
  scrolled?: boolean;
}

export const TOP_APP_BAR_HEIGHT = 48;

export function TopAppBar({ navigation, title, children, scrolled = false }: TopAppBarProps) {
  const theme = useTheme() as AppTheme;
  return (
    <View
      testID="top-app-bar"
      accessibilityRole="toolbar"
      style={{
        height: TOP_APP_BAR_HEIGHT,
        flexDirection: "row",
        alignItems: "center",
        flexShrink: 0,
        paddingHorizontal: spacing.xs,
        gap: spacing.xs,
        backgroundColor: scrolled ? theme.extraColors.surfaceContainer : theme.colors.surface,
      }}
    >
      <IconAction ref={navigation.ref} icon="menu" label={navigation.label} onPress={navigation.onPress} expanded={navigation.expanded} testID="nav-toggle" />
      <View style={{ flex: 1, minWidth: 0, paddingHorizontal: spacing.xs }}>
        <Text variant="titleLarge" numberOfLines={1} accessibilityRole="header" style={{ color: theme.colors.onSurface }}>
          {title}
        </Text>
      </View>
      {children}
    </View>
  );
}
