// One card of the Settings page (#2277 FR-009, FR-011, research R8): a Material card with a visible
// boundary, a title, an optional one-line description and its content. It is a labelled region, so
// assistive technology lists it as a landmark, and its title is a heading. A collapsible card has a
// toggle in its header that hides and shows the content; the title stays.
import React, { useState, type ReactNode } from "react";
import { View, type LayoutChangeEvent } from "react-native";
import { Card, Text, useTheme } from "react-native-paper";
import { useT } from "../i18n/IntlProvider";
import { spacing } from "../theme/tokens.generated";
import { IconAction } from "./IconAction";

export interface SettingsCardProps {
  title: string;
  description?: string;
  children?: ReactNode;
  testID?: string;
  /** Shows a toggle that hides and shows the content. */
  collapsible?: boolean;
  /** Starts collapsed (only with `collapsible`). */
  initiallyCollapsed?: boolean;
  /** A section's card is elevated; a group inside it is outlined (the default). */
  level?: "section" | "group";
  /** The region's accessible name when the title alone repeats on the page (a daemon's or a project's group); the title by default. */
  label?: string;
  /** The title's heading level; 2 for a section, 3 for a group by default. */
  headingLevel?: number;
  /** Text under the title, beside it (an identity, a status). */
  subtitle?: string;
  onLayout?: (event: LayoutChangeEvent) => void;
}

export function SettingsCard({ title, description, children, testID, collapsible = false, initiallyCollapsed = false, level = "group", label = title, headingLevel, subtitle, onLayout }: SettingsCardProps) {
  const t = useT();
  const theme = useTheme();
  const [collapsed, setCollapsed] = useState(collapsible && initiallyCollapsed);
  const section = level === "section";
  return (
    <Card
      // Both levels draw their own 1 px outline, so the boundary is on the card's element on every
      // engine (Paper's outlined mode draws it on a sibling); a section sits on a raised tone.
      mode="contained"
      testID={testID}
      onLayout={onLayout}
      style={{ backgroundColor: section ? theme.colors.elevation.level1 : theme.colors.surface, borderWidth: 1, borderColor: theme.colors.outlineVariant }}
    >
      <View role="region" accessibilityLabel={label} aria-label={label} style={{ padding: spacing.md, gap: spacing.sm }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
          <View style={{ flex: 1, minWidth: 0 }}>
            <Text variant={section ? "headlineSmall" : "titleMedium"} accessibilityRole="header" aria-level={headingLevel ?? (section ? 2 : 3)}>
              {title}
            </Text>
            {subtitle ? (
              <Text variant="labelMedium" style={{ color: theme.colors.onSurfaceVariant }}>
                {subtitle}
              </Text>
            ) : null}
            {description ? (
              <Text variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant }}>
                {description}
              </Text>
            ) : null}
          </View>
          {collapsible ? (
            <IconAction
              icon={collapsed ? "chevron-down" : "chevron-up"}
              label={t(collapsed ? "settings.card.expand" : "settings.card.collapse", { title })}
              expanded={!collapsed}
              onPress={() => setCollapsed((c) => !c)}
              testID={testID ? `${testID}-toggle` : undefined}
            />
          ) : null}
        </View>
        {/* Hidden, not unmounted: the groups inside keep their unsaved edits while collapsed (FR-014). */}
        <View style={{ gap: spacing.md, display: collapsed ? "none" : "flex" }}>{children}</View>
      </View>
    </Card>
  );
}
