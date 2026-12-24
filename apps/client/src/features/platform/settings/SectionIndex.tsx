// The Settings page's section index (#2277 FR-010, research R8): one entry per section, the current
// one marked. Wide, it is a column beside the cards; narrow, a row of chips under the top bar that
// scrolls sideways. Either way it stays put while the cards scroll, so it is always reachable.
import React from "react";
import { Pressable, ScrollView, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { useFocusRing } from "../../../platform/focusRing";
import { shape, spacing } from "../../../theme/tokens.generated";

export interface SectionIndexEntry<Id extends string> {
  id: Id;
  label: string;
}

export interface SectionIndexProps<Id extends string> {
  entries: readonly SectionIndexEntry<Id>[];
  current: Id | undefined;
  onSelect(id: Id): void;
  /** The index's accessible name. */
  label: string;
  /** A row of chips (narrow) instead of a column (wide). */
  horizontal?: boolean;
  /** The entries' testIDs are `<prefix><id>`. */
  testIDPrefix?: string;
  testID?: string;
}

export function SectionIndex<Id extends string>({ entries, current, onSelect, label, horizontal = false, testIDPrefix = "section-", testID }: SectionIndexProps<Id>) {
  const items = entries.map((e) => (
    <IndexItem key={e.id} testID={`${testIDPrefix}${e.id}`} label={e.label} current={e.id === current} chip={horizontal} onPress={() => onSelect(e.id)} />
  ));
  if (horizontal) {
    return (
      <View testID={testID} role="navigation" accessibilityLabel={label} aria-label={label}>
        <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={{ gap: spacing.xs, paddingHorizontal: spacing.sm, paddingVertical: spacing.xs }}>
          {items}
        </ScrollView>
      </View>
    );
  }
  return (
    <View testID={testID} role="navigation" accessibilityLabel={label} aria-label={label} style={{ gap: spacing.xs }}>
      {items}
    </View>
  );
}

function IndexItem({ label, current, chip, onPress, testID }: { label: string; current: boolean; chip: boolean; onPress(): void; testID: string }) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  return (
    <Pressable
      testID={testID}
      accessibilityRole="link"
      accessibilityLabel={label}
      aria-current={current ? "location" : undefined}
      onPress={onPress}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      style={[
        {
          minHeight: chip ? 40 : 48,
          justifyContent: "center",
          paddingHorizontal: spacing.md,
          borderRadius: shape.full,
          borderWidth: chip ? 1 : 0,
          borderColor: theme.colors.outlineVariant,
          backgroundColor: current ? theme.colors.secondaryContainer : "transparent",
        },
        ring.style,
      ]}
    >
      <Text variant="labelLarge" style={{ color: current ? theme.colors.onSecondaryContainer : theme.colors.onSurfaceVariant }}>
        {label}
      </Text>
    </Pressable>
  );
}
