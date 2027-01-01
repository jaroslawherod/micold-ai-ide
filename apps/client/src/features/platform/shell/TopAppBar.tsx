// The MD3 small top app bar (2174 FR-007, FR-041, contracts/client-ui.md TopAppBar): the navigation
// icon, the Micold mark and title as one home link (BUG-2231), then the trailing actions, 48 px tall. When content scrolls under it, it takes the
// surface-container tone. A plain row, not Paper's Appbar.Header: that one sizes itself to MD3's
// 64 px and rewrites its children's colours and spacing, which the 48 px bar and IconAction do not want.
import React, { type ReactNode, type Ref } from "react";
import { Pressable, View, type ViewStyle } from "react-native";
import { Badge, useTheme } from "react-native-paper";
import type { AppTheme } from "../../../theme/buildTheme";
import { shape, spacing } from "../../../theme/tokens.generated";
import { useFocusRing } from "../../../platform/focusRing";
import { AppText } from "../../../ui/AppText";
import { IconAction } from "../../../ui/IconAction";
import { MicoldMark } from "../../../ui/MicoldMark";

export interface TopAppBarProps {
  /** `mark`: a small dot on the icon, whose reason the label says (#3030). */
  navigation: { label: string; mark?: boolean; onPress(): void; expanded?: boolean; ref?: Ref<React.ComponentRef<typeof View>> };
  title: string;
  /** The Micold mark and the title as one link home (BUG-2231); `label` is its accessible name. */
  home: { label: string; onPress(): void };
  /** What follows the home link: the screen's part of the bar and the trailing actions. */
  children?: ReactNode;
  /** False: the mark alone, where room runs out (3069 FR-011). */
  showTitle?: boolean;
  /** The width of the mark and name, so that what follows starts where the content does. */
  homeWidth?: number;
  onTitleWidth?(width: number): void;
  scrolled?: boolean;
}

export const TOP_APP_BAR_HEIGHT = 48;
const MARK_SIZE = 8;
// What follows is fitted from measured widths, which arrive after a frame is drawn: until then a row wider than
// the window is cut here and never scrolls the page (#3407). `clip`, not
// `hidden`: nothing scrolls it, and a focus ring may still leave it upwards and downwards.
const CLIP_ACROSS = { overflowX: "clip" } as unknown as ViewStyle;

export function TopAppBar({ navigation, title, home, children, scrolled = false, showTitle = true, homeWidth, onTitleWidth }: TopAppBarProps) {
  const theme = useTheme() as AppTheme;
  const ring = useFocusRing(theme.colors.primary, true);
  return (
    <View
      testID="top-app-bar"
      accessibilityRole="toolbar"
      style={[{
        height: TOP_APP_BAR_HEIGHT,
        flexDirection: "row",
        alignItems: "center",
        flexShrink: 0,
        paddingHorizontal: spacing.xs,
        gap: spacing.xs,
        backgroundColor: scrolled ? theme.extraColors.surfaceContainer : theme.colors.surface,
      }, CLIP_ACROSS]}
    >
      <View>
        <IconAction ref={navigation.ref} icon="menu" label={navigation.label} onPress={navigation.onPress} expanded={navigation.expanded} testID="nav-toggle" />
        {navigation.mark ? (
          <View pointerEvents="none" aria-hidden style={{ position: "absolute", top: spacing.sm, end: spacing.sm }}>
            <Badge testID="nav-toggle-mark" size={MARK_SIZE} />
          </View>
        ) : null}
      </View>
      <View style={{ flexShrink: 0, minWidth: homeWidth, flexDirection: "row" }}>
        <Pressable
          testID="home-link"
          accessibilityRole="link"
          accessibilityLabel={home.label}
          onPress={home.onPress}
          onFocus={ring.onFocus}
          onBlur={ring.onBlur}
          style={({ pressed, hovered }: { pressed: boolean; hovered?: boolean }) => [
            { height: TOP_APP_BAR_HEIGHT, minWidth: 0, flexShrink: 1, flexDirection: "row", alignItems: "center", gap: spacing.sm, paddingHorizontal: spacing.xs, borderRadius: shape.medium },
            pressed || hovered ? { backgroundColor: theme.colors.surfaceVariant } : null,
            ring.style,
          ]}
        >
          <MicoldMark />
          {showTitle ? (
            <View onLayout={(e) => onTitleWidth?.(e.nativeEvent.layout.width + spacing.sm)} style={{ flexShrink: 0 }}>
              <AppText role="bodyStrong" numberOfLines={1}>
                {title}
              </AppText>
            </View>
          ) : null}
        </Pressable>
      </View>
      {children}
      {/* Over the 48 px targets, which would else hide a border of the bar's own. */}
      <View testID="top-app-bar-line" pointerEvents="none" style={{ position: "absolute", start: 0, end: 0, bottom: 0, height: 1, backgroundColor: theme.colors.outlineVariant }} />
    </View>
  );
}
