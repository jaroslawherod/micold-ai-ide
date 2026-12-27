// The MD3 standard navigation drawer (2174 FR-021, FR-025, contracts/client-ui.md NavigationDrawer):
// `width` wide (the remembered `drawerWidth`), on the surface-container-low tone with a divider at its
// end edge. `header` (the FAB and the Overview destination) stays put while `children` scroll;
// `footer` sits below them. With `onResize`, a `ResizeHandle` on the end edge drags or steps the width
// within 240–480 px; the drawer follows the drag and `onResize` gets the width on release (FR-026).
// `maxWidth` caps what is shown and dragged, not the remembered `width` (#2989 R11).
import React, { useState, type ReactNode } from "react";
import { ScrollView, StyleSheet, View } from "react-native";
import { useTheme } from "react-native-paper";
import { DRAWER_MAX_WIDTH, DRAWER_MIN_WIDTH } from "../../../platform/preferences";
import type { AppTheme } from "../../../theme/buildTheme";
import { spacing } from "../../../theme/tokens.generated";
import { ResizeHandle } from "./ResizeHandle";

export interface NavigationDrawerProps {
  width: number;
  /** The most the page leaves the drawer; at least the drawer's least width. */
  maxWidth?: number;
  /** The landmark's name. */
  label: string;
  header: ReactNode;
  children: ReactNode;
  footer?: ReactNode;
  /** Makes the end edge a resize handle; called with the width on release and on each key. */
  onResize?(width: number): void;
  /** The resize handle's name. */
  resizeLabel?: string;
}

export function NavigationDrawer({ width, maxWidth = DRAWER_MAX_WIDTH, label, header, children, footer, onResize, resizeLabel }: NavigationDrawerProps) {
  const theme = useTheme() as AppTheme;
  // The width while a drag is under way; the remembered one otherwise.
  const [live, setLive] = useState<number | undefined>(undefined);
  const max = Math.max(DRAWER_MIN_WIDTH, Math.min(DRAWER_MAX_WIDTH, maxWidth));
  const shown = Math.min(live ?? width, max);
  return (
    <View
      testID="drawer"
      role="navigation"
      accessibilityLabel={label}
      style={{
        width: shown,
        flexShrink: 0,
        backgroundColor: theme.extraColors.surfaceContainerLow,
        borderEndWidth: StyleSheet.hairlineWidth,
        borderColor: theme.colors.outlineVariant,
      }}
    >
      <View style={{ padding: spacing.md, paddingBottom: spacing.xs, gap: spacing.sm }}>{header}</View>
      <ScrollView testID="drawer-body" style={{ flex: 1 }}>{children}</ScrollView>
      {footer ? <View style={{ padding: spacing.md }}>{footer}</View> : null}
      {onResize ? (
        <ResizeHandle
          value={shown}
          min={DRAWER_MIN_WIDTH}
          max={max}
          label={resizeLabel ?? label}
          onChange={setLive}
          onCommit={(v) => {
            setLive(undefined);
            // At the cap nothing was chosen: the remembered, wider width stays.
            if (v !== Math.min(width, max)) onResize(v);
          }}
        />
      ) : null}
    </View>
  );
}
