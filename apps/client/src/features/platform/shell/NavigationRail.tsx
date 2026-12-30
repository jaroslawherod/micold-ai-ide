// The navigation rail (L1, theme A; 2174 FR-026, FR-042, US7 scenario 3, contracts/client-ui.md NavigationRail):
// what the drawer collapses to on a wide screen, at most 80 px wide, on the drawer's tone, holding in
// order the icon-only New session FAB, the destinations (an icon over its label), what `foot` holds (#3030)
// and the expand control. The destinations scroll when they do not fit; the rest stays (#2989). The
// selected destination is a `primaryContainer` tile holding its icon and label (R-LIST-1, #3127).
import React, { type ReactNode } from "react";
import { Pressable, ScrollView, View } from "react-native";
import { Badge, Icon, useTheme } from "react-native-paper";
import { useFocusRing } from "../../../platform/focusRing";
import type { AppTheme } from "../../../theme/buildTheme";
import { shape, spacing, state } from "../../../theme/tokens.generated";
import { stateLayer } from "../../../ui/AppListRow";
import { AppText } from "../../../ui/AppText";
import { Tooltip } from "../../../ui/Tooltip";
import { IconAction } from "../../../ui/IconAction";
import { useIsRtl } from "../../../platform/direction";

/** The rail's width, in px (MD3: 80). */
export const RAIL_WIDTH = 80;

export interface RailDestination {
  id: string;
  /** A MaterialCommunityIcons name. */
  icon: string;
  label: string;
  selected?: boolean;
  /** A number at the icon's corner, with its words for screen readers. */
  badge?: { count: number; label: string };
  onPress(): void;
}

export interface NavigationRailProps {
  /** The landmark's name. */
  label: string;
  /** The expand control's name. */
  expandLabel: string;
  fab: ReactNode;
  destinations: readonly RailDestination[];
  /** Stays put under the destinations. */
  foot?: ReactNode;
  onExpand(): void;
}

export function NavigationRail({ label, expandLabel, fab, destinations, foot, onExpand }: NavigationRailProps) {
  const theme = useTheme() as AppTheme;
  const rtl = useIsRtl();
  return (
    <View
      testID="rail"
      role="navigation"
      accessibilityLabel={label}
      style={{
        width: RAIL_WIDTH,
        flexShrink: 0,
        alignItems: "center",
        paddingVertical: spacing.md,
        gap: spacing.md,
        backgroundColor: theme.extraColors.surfaceContainerLow,
        borderEndWidth: 1,
        borderColor: theme.colors.outlineVariant,
      }}
    >
      {fab}
      <ScrollView testID="rail-body" style={{ flex: 1, alignSelf: "stretch" }} contentContainerStyle={{ alignItems: "center", gap: spacing.md }}>
        {destinations.map((d) => (
          <Destination key={d.id} destination={d} />
        ))}
      </ScrollView>
      {foot}
      <View>
        <IconAction icon={rtl ? "chevron-double-left" : "chevron-double-right"} label={expandLabel} onPress={onExpand} expanded={false} testID="rail-expand" />
      </View>
    </View>
  );
}

function Destination({ destination: d }: { destination: RailDestination }) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary, true);
  return (
    // Its label is one short line: the whole of it shows on hover and focus.
    <Tooltip title={d.label}>
      <Pressable
        testID={`rail-destination-${d.id}`}
        accessibilityRole="button"
        accessibilityLabel={d.badge ? `${d.label}, ${d.badge.label}` : d.label}
        aria-current={d.selected ? "page" : undefined}
        onPress={d.onPress}
        onFocus={ring.onFocus}
        onBlur={ring.onBlur}
        style={({ hovered, pressed }: { hovered?: boolean; pressed: boolean }) => [
          {
            alignItems: "center",
            gap: spacing.xs,
            width: RAIL_WIDTH - 2 * spacing.xs,
            paddingVertical: spacing.xs,
            paddingHorizontal: spacing.xs,
            borderRadius: shape.medium,
            backgroundColor: d.selected ? theme.colors.primaryContainer : pressed ? stateLayer(theme.colors.onSurface, state.opacity.pressed) : hovered ? stateLayer(theme.colors.onSurface, state.opacity.hover) : "transparent",
          },
          ring.style,
        ]}
      >
        {/* Its own box, so the badge sits at the icon's corner, not over it. */}
        <View style={{ paddingHorizontal: spacing.md }}>
          <Icon source={d.icon} size={24} color={d.selected ? theme.colors.onPrimaryContainer : theme.colors.onSurfaceVariant} />
          {d.badge ? (
            <Badge testID={`rail-badge-${d.id}`} style={{ position: "absolute", top: 0, end: 0 }}>
              {d.badge.count}
            </Badge>
          ) : null}
        </View>
        <AppText role="labelMedium" tone={d.selected ? "onSelected" : "muted"} numberOfLines={1}>
          {d.label}
        </AppText>
      </Pressable>
    </Tooltip>
  );
}
