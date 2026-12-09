// One worktree row of the New session Picker (2310 FR-007): its name, branch, session count and, when it
// has one, its status. A row that is not selectable (an unusable worktree, or the selection that is gone)
// is dimmed and cannot be pressed. A radio, so the group reads as one choice; `label` is its full text.
import React, { useEffect, useRef } from "react";
import { Pressable, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { useFocusRing } from "../platform/focusRing";
import { shape, spacing } from "../theme/tokens.generated";

export interface PickerRowProps {
  title: string;
  /** Absent for a worktree that is gone: nothing is known of it. */
  branch?: string;
  /** The number of sessions, translated. */
  count?: string;
  /** The worktree's status, or that it is unavailable, translated. */
  status?: string;
  selected: boolean;
  selectable: boolean;
  /** The row's accessible name: all of the above in one sentence. */
  label: string;
  onPress(): void;
  testID?: string;
}

type Scrollable = { scrollIntoView?: (options: { block: "nearest" }) => void };

/** Scrolls a row into its list's window where the platform can (the web); elsewhere nothing happens. */
export function reveal(el: Scrollable | null): void {
  el?.scrollIntoView?.({ block: "nearest" });
}

export function PickerRow({ title, branch, count, status, selected, selectable, label, onPress, testID }: PickerRowProps) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const ref = useRef<Scrollable | null>(null);
  // An arrow key moves the selection to a row that may be outside the list's window.
  useEffect(() => {
    if (selected) reveal(ref.current);
  }, [selected]);
  const ink = selected ? theme.colors.onSecondaryContainer : theme.colors.onSurface;
  return (
    <Pressable
      ref={ref as React.Ref<never>}
      testID={testID}
      role="radio"
      accessibilityLabel={label}
      accessibilityState={{ checked: selected, disabled: !selectable }}
      // react-native-web drops `accessibilityState` here, so the browser (and its tests) saw no state (#2205).
      aria-checked={selected}
      aria-disabled={!selectable}
      disabled={!selectable}
      onPress={onPress}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      style={[
        {
          flexDirection: "row",
          alignItems: "center",
          gap: spacing.sm,
          minHeight: 44,
          paddingHorizontal: spacing.md,
          paddingVertical: spacing.xs,
          borderRadius: shape.medium,
          backgroundColor: selected ? theme.colors.secondaryContainer : "transparent",
          opacity: selectable ? 1 : 0.6,
        },
        ring.style,
      ]}
    >
      <Text style={{ color: theme.colors.primary }}>{selected ? "◉" : "○"}</Text>
      <View style={{ flex: 1 }}>
        <Text variant="bodyLarge" numberOfLines={1} style={{ color: ink }}>
          {title}
        </Text>
        {branch !== undefined ? (
          <Text variant="bodySmall" numberOfLines={1} style={{ color: selected ? ink : theme.colors.onSurfaceVariant }}>
            {branch}
          </Text>
        ) : null}
      </View>
      <View style={{ alignItems: "flex-end" }}>
        {count !== undefined ? (
          <Text variant="labelMedium" style={{ color: selected ? ink : theme.colors.onSurfaceVariant }}>
            {count}
          </Text>
        ) : null}
        {status !== undefined ? (
          <Text variant="labelSmall" style={{ color: theme.colors.error }}>
            {status}
          </Text>
        ) : null}
      </View>
    </Pressable>
  );
}
