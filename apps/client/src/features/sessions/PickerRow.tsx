// One worktree row of the New session Picker (2310 FR-007): its name, branch, session count and, when it
// has one, its status. A row that is not selectable (an unusable worktree, or the selection that is gone)
// is dimmed and cannot be pressed. A radio, so the group reads as one choice; `label` is its full text.
import React, { useEffect, useRef } from "react";
import { Pressable, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { useFocusRing } from "../../platform/focusRing";
import { shape, spacing } from "../../theme/tokens.generated";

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

type Box = { top: number; bottom: number };
type Measurable = { getBoundingClientRect?: () => Box; parentElement?: Measurable | null; scrollTop?: number; clientHeight?: number; scrollHeight?: number; tagName?: string; overflowY?: string };

const SCROLLING = ["auto", "scroll"];

/** A list that scrolls on its own: overflowing and styled to scroll, and never the page (`html`, `body`). */
function isScrollList(el: Measurable): boolean {
  if (el.tagName === "BODY" || el.tagName === "HTML") return false;
  if ((el.scrollHeight ?? 0) <= (el.clientHeight ?? 0)) return false;
  const overflowY = typeof Element !== "undefined" && el instanceof Element ? getComputedStyle(el).overflowY : (el.overflowY ?? "auto");
  return SCROLLING.includes(overflowY);
}

/**
 * Scrolls the list a row is in so the row is inside its window, where the platform can (the web); elsewhere
 * nothing happens. Only that list moves: `scrollIntoView` would scroll the page behind the dialog too.
 */
export function reveal(el: Measurable | null): void {
  let list = el?.parentElement;
  while (list && !isScrollList(list)) list = list.parentElement;
  const row = el?.getBoundingClientRect?.();
  const port = list?.getBoundingClientRect?.();
  if (!list || !row || !port) return;
  const above = row.top - port.top;
  const below = row.bottom - port.bottom;
  if (above < 0) list.scrollTop = (list.scrollTop ?? 0) + above;
  else if (below > 0) list.scrollTop = (list.scrollTop ?? 0) + below;
}

export function PickerRow({ title, branch, project, count, status, problem, selected, selectable, label, onPress, testID }: PickerRowProps) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const ref = useRef<Measurable | null>(null);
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
            {project !== undefined ? `${project} · ${branch}` : branch}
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
          <Text variant="labelSmall" style={{ color: problem ? theme.colors.error : theme.colors.onSurfaceVariant }}>
            {status}
          </Text>
        ) : null}
      </View>
    </Pressable>
  );
}
