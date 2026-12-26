// The Settings page's section index (#2277 FR-010, research R8; #2381 M5.6): a row of tabs under the
// header at every width, one per section, the current one underlined. It scrolls sideways when the
// window is narrower than the row, and stays put while the cards scroll, so it is always reachable.
// The entries are links to places on one page, not tabs that swap a panel, and say so.
import React from "react";
import { Pressable, ScrollView, View } from "react-native";
import { useTheme } from "react-native-paper";
import { useFocusRing } from "../../../platform/focusRing";
import { spacing } from "../../../theme/tokens.generated";
import { AppText } from "../../../ui";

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
  /** The entries' testIDs are `<prefix><id>`. */
  testIDPrefix?: string;
  testID?: string;
}

export function SectionIndex<Id extends string>({ entries, current, onSelect, label, testIDPrefix = "section-", testID }: SectionIndexProps<Id>) {
  return (
    <View testID={testID} role="navigation" accessibilityLabel={label} aria-label={label}>
      <ScrollView horizontal showsHorizontalScrollIndicator={false} contentContainerStyle={{ gap: spacing.sm, paddingHorizontal: spacing.md }}>
        {entries.map((e) => (
          <IndexItem key={e.id} testID={`${testIDPrefix}${e.id}`} label={e.label} current={e.id === current} onPress={() => onSelect(e.id)} />
        ))}
      </ScrollView>
    </View>
  );
}

/** The touch target (R-DENS-1) and the current tab's line. */
const TAB_HEIGHT = 40;
const TAB_LINE = 2;

function IndexItem({ label, current, onPress, testID }: { label: string; current: boolean; onPress(): void; testID: string }) {
  const { colors } = useTheme();
  const ring = useFocusRing(colors.primary);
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
        { minHeight: TAB_HEIGHT, justifyContent: "center", paddingHorizontal: spacing.xs, borderBottomWidth: TAB_LINE, borderBottomColor: current ? colors.primary : "transparent" },
        ring.style,
        // Inside the tab: the row clips what is drawn around it.
        ring.style ? { outlineOffset: -TAB_LINE } : null,
      ]}
    >
      <AppText role={current ? "bodyStrong" : "body"} tone={current ? "default" : "muted"}>
        {label}
      </AppText>
    </Pressable>
  );
}
