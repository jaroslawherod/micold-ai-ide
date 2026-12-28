// One worktree row of the New session Picker (2310 FR-007): its name, branch, session count and, when it
// has one, its status. A row that is not selectable (an unusable worktree, or the selection that is gone)
// is dimmed and cannot be pressed. A radio, so the group reads as one choice; `label` is its full text.
import React, { useEffect, useRef } from "react";
import { Pressable, View } from "react-native";
import { useTheme } from "react-native-paper";
import { useFocusRing } from "../../platform/focusRing";
import { reveal, type Measurable } from "../../platform/reveal";
import { shape, spacing } from "../../theme/tokens.generated";
import { AppText } from "../../ui/AppText";

export interface PickerRowProps {
  title: string;
  /** Absent for a worktree that is gone: nothing is known of it. */
  branch?: string;
  /** The project, shown before the branch where the row is not under its project's heading (Recent). */
  project?: string;
  /** The number of sessions, translated. */
  count?: string;
  /** The worktree's status, or that it is unavailable, translated. */
  status?: string;
  /** The status is a problem (missing, prunable, unavailable), so it reads as an error; a locked one does not. */
  problem?: boolean;
  selected: boolean;
  selectable: boolean;
  /** The row's accessible name: all of the above in one sentence. */
  label: string;
  onPress(): void;
  testID?: string;
}

export function PickerRow({ title, branch, project, count, status, problem, selected, selectable, label, onPress, testID }: PickerRowProps) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary, true);
  const ref = useRef<Measurable | null>(null);
  // An arrow key moves the selection to a row that may be outside the list's window.
  useEffect(() => {
    if (selected) reveal(ref.current);
  }, [selected]);
  const ink = selected ? "onSelected" : "default";
  const quiet = selected ? "onSelected" : "muted";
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
          backgroundColor: selected ? theme.colors.primaryContainer : "transparent",
          opacity: selectable ? 1 : 0.6,
        },
        ring.style,
      ]}
    >
      <AppText tone="accent">{selected ? "◉" : "○"}</AppText>
      <View style={{ flex: 1 }}>
        <AppText role="bodyLarge" tone={ink} numberOfLines={1}>
          {title}
        </AppText>
        {branch !== undefined ? (
          <AppText role="caption" tone={quiet} numberOfLines={1}>
            {project !== undefined ? `${project} · ${branch}` : branch}
          </AppText>
        ) : null}
      </View>
      <View style={{ alignItems: "flex-end" }}>
        {count !== undefined ? (
          <AppText role="labelMedium" tone={quiet}>
            {count}
          </AppText>
        ) : null}
        {status !== undefined ? (
          <AppText role="labelSmall" tone={problem ? "danger" : "muted"}>
            {status}
          </AppText>
        ) : null}
      </View>
    </Pressable>
  );
}
