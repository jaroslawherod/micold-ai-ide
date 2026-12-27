// The Settings page's cards and their groups (#2277 FR-009, FR-011, research R8; #2381 M5.6). A section
// is a card (R-CARD-1), the only level that is one: a group inside it is a block under a divider, so
// cards do not nest. Either is a labelled region, so assistive technology lists it as a landmark, and
// its title is a heading. A collapsible one has a toggle in its header that hides and shows the
// content; the title stays. `SettingsColumns` lays the groups of a full-width card in columns.
import React, { Children, isValidElement, useState, type ReactNode } from "react";
import { Platform, View, type LayoutChangeEvent, type ViewStyle } from "react-native";
import { useTheme } from "react-native-paper";
import { useT } from "../i18n/IntlProvider";
import { useLayout } from "../theme/layout";
import { spacing } from "../theme/tokens.generated";
import { AppCard } from "./AppCard";
import { AppText } from "./AppText";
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
  /** A section is a card; a group inside it is a block under a divider (the default). */
  level?: "section" | "group";
  /** A short section, which shares its row with the next one; any other fills the row. */
  half?: boolean;
  /** How tall a group is beside the others of its `SettingsColumns`, about: 1 by default. It balances the columns. */
  weight?: number;
  /** The region's accessible name when the title alone repeats on the page (a daemon's or a project's group); the title by default. */
  label?: string;
  /** The title's heading level; 2 for a section, 3 for a group by default. */
  headingLevel?: number;
  /** Text under the title, beside it (an identity, a status). */
  subtitle?: string;
  onLayout?: (event: LayoutChangeEvent) => void;
}

export function SettingsCard({ title, description, children, testID, collapsible = false, initiallyCollapsed = false, level = "group", half = false, label = title, headingLevel, subtitle, onLayout }: SettingsCardProps) {
  const t = useT();
  const [collapsed, setCollapsed] = useState(collapsible && initiallyCollapsed);
  const section = level === "section";
  const region = (
    <View role="region" accessibilityLabel={label} aria-label={label} style={{ gap: spacing.sm }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm }}>
        <View style={{ flex: 1, minWidth: 0 }}>
          <AppText role={section ? "heading" : "bodyStrong"} accessibilityRole="header" level={headingLevel ?? (section ? 2 : 3)}>
            {title}
          </AppText>
          {subtitle ? (
            <AppText role="caption" tone="muted">
              {subtitle}
            </AppText>
          ) : null}
          {description ? (
            <AppText role="caption" tone="muted">
              {description}
            </AppText>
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
  );
  if (!section) return <SettingsBlock testID={testID}>{region}</SettingsBlock>;
  return (
    <View onLayout={onLayout} style={{ flexGrow: 1, flexShrink: 1, flexBasis: half ? HALF_BASIS : "100%", minWidth: 0 }}>
      <AppCard testID={testID} fill>
        {region}
      </AppCard>
    </View>
  );
}

/** Two short sections fit a row at any width and a third does not; one alone in its row grows to fill it. */
const HALF_BASIS = "40%";

/** A part of a card under its own divider: a group, or a piece of one that has its own heading. */
export function SettingsBlock({ children, testID }: { children: ReactNode; testID?: string }) {
  const { colors } = useTheme();
  return (
    <View testID={testID} style={{ borderTopWidth: 1, borderColor: colors.outlineVariant, paddingTop: spacing.md, gap: spacing.sm }}>
      {children}
    </View>
  );
}

/** The narrowest a column of groups gets, in px: a labelled field and its button read in one line. */
const COLUMN_MIN = 340;
/** The most columns a card has: more would leave fields too far from their headings. */
const COLUMNS_MAX = 3;
/** The page's gutters, the card's padding and its borders: what a full-width card's columns do not get, in px. */
const OUTSIDE = 2 * (spacing.lg + spacing.md + 1);

/** How many columns `items` groups take in a full-width card of a window `width` px wide: one when narrow, never more than there are groups. */
export function columnsFor(width: number, wide: boolean, items: number): number {
  if (!wide) return 1;
  const fit = Math.floor((width - OUTSIDE + spacing.lg) / (COLUMN_MIN + spacing.lg));
  return Math.max(1, Math.min(COLUMNS_MAX, items, fit));
}

/**
 * The column of each group, by the groups' weights: they fill one column after the other, none left
 * empty, and the heaviest column is as light as their order allows.
 */
export function columnsOf(weights: readonly number[], columns: number): number[] {
  const total = weights.reduce((sum, w) => sum + w, 0);
  for (let most = Math.max(Math.ceil(total / columns), ...weights); ; most += 1) {
    let column = 0;
    let filled = 0;
    const placed = weights.map((weight, i) => {
      if (i > 0 && column < columns - 1 && (filled + weight > most || weights.length - i === columns - 1 - column)) {
        column += 1;
        filled = 0;
      }
      filled += weight;
      return column;
    });
    // Only the last column can be over: the others were closed in time.
    if (filled <= most) return placed;
  }
}

/** A group's `weight`, when it says one. */
const weightOf = (item: ReactNode): number => (isValidElement<{ weight?: number }>(item) ? item.props.weight : undefined) ?? 1;

/**
 * The groups of a full-width card, in columns read top to bottom. The browser's own columns draw them:
 * the groups stay the children of one element, so a change of the window's width keeps their unsaved
 * edits, and each group is told where its column starts, so one that grows never moves another to the
 * next column.
 */
export function SettingsColumns({ children }: { children: ReactNode }) {
  const { width, wide } = useLayout();
  const items = Children.toArray(children);
  if (Platform.OS !== "web") return <View style={{ gap: spacing.md }}>{items}</View>;
  const columns = columnsFor(width, wide, items.length);
  const placed = columnsOf(items.map(weightOf), columns);
  return (
    <View style={{ display: "block", columnCount: columns, columnGap: spacing.lg, marginBottom: -spacing.md } as unknown as ViewStyle}>
      {items.map((item, i) => {
        const starts = i > 0 && placed[i] !== placed[i - 1];
        return (
          <View key={isValidElement(item) ? item.key : i} style={{ marginBottom: spacing.md, breakInside: "avoid", breakBefore: starts ? "column" : "auto" } as unknown as ViewStyle}>
            {item}
          </View>
        );
      })}
    </View>
  );
}
