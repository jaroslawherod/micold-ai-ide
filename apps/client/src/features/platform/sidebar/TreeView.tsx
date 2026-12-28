// A keyboard tree (2174 FR-019, FR-035, FR-036; contracts/client-ui.md TreeView; WAI-ARIA tree pattern):
// `role="tree"` over flat `treeitem` rows carrying `aria-level`, `aria-expanded`, `aria-setsize` and
// `aria-posinset`. One roving tab stop: Up/Down move between shown rows, Right opens a row or moves to
// its first child, Left closes it or moves to its parent, Home/End go to the ends, Enter activates;
// Left and Right swap under a right-to-left locale. A row's own buttons are out of the tab order:
// Shift+F10 (or the context-menu key) moves to the first of them, Escape back to the row. A chevron
// opens and closes a row for the pointer.
import React, { useEffect, useRef, useState, type ReactNode } from "react";
import { Platform, Pressable, View } from "react-native";
import { Icon, useTheme } from "react-native-paper";
import { useFocusRing } from "../../../platform/focusRing";
import { shape, spacing, state } from "../../../theme/tokens.generated";
import { LIST_ROW_MIN_HEIGHT, stateLayer } from "../../../ui/AppListRow";
import { useIsRtl } from "../../../platform/direction";

export interface TreeItem {
  key: string;
  /** 1 for a top-level row. */
  level: number;
  parentKey?: string;
  setSize: number;
  posInSet: number;
  expandable: boolean;
  expanded: boolean;
}

export interface TreeViewProps<T extends TreeItem> {
  /** The tree's accessible name. */
  label: string;
  items: readonly T[];
  onExpand(key: string, expanded: boolean): void;
  /** Enter or a press on a row. */
  onActivate(item: T): void;
  renderItem(item: T): ReactNode;
  /** A row's accessible name: the full text of what it shows. */
  labelOf?(item: T): string;
  /** A row's test id; "tree-item" by default. */
  itemTestID?(item: T): string;
  /** The row marked selected (`aria-selected`); also the tab stop until the keyboard moves. */
  selectedKey?: string;
  /** A second marked row, the one shown in the page (`aria-current`): the open session. */
  currentKey?: string;
  /** Greyed rows (still focusable). */
  dimmed?(item: T): boolean;
  /** Whether two items show the same thing: an unchanged row skips rendering (SC-002). `===` by default. */
  sameItem?(a: T, b: T): boolean;
  /** Changes when something every row's content reads changes: the rows render again then. */
  deps?: unknown;
  /** Mirrors Left and Right; the locale's direction by default. */
  rtl?: boolean;
  testID?: string;
}

type Element = { focus?: () => void; querySelector?: (s: string) => Element | null; ownerDocument?: { activeElement: unknown; body: unknown } };
type KeyEvent = { nativeEvent: { key: string; shiftKey?: boolean; altKey?: boolean; ctrlKey?: boolean; metaKey?: boolean }; preventDefault?: () => void; stopPropagation?: () => void; target?: unknown; currentTarget?: unknown };

/** The key that takes the tab stop when `key` is gone: its nearest shown ancestor, else the first row. */
function survivor(key: string | undefined, shown: ReadonlySet<string>, parents: ReadonlyMap<string, string | undefined>, first: string | undefined): string | undefined {
  let at = key;
  const seen = new Set<string>();
  while (at !== undefined && !shown.has(at) && !seen.has(at)) {
    seen.add(at);
    at = parents.get(at);
  }
  return at !== undefined && shown.has(at) ? at : first;
}

const ROW_ACTION = 'button, [role="button"], [role="link"]';

interface RowProps<T extends TreeItem> {
  item: T;
  label?: string;
  testID: string;
  tabStop: boolean;
  selected: boolean;
  current: boolean;
  rtl: boolean;
  dimmed: boolean;
  deps: unknown;
  sameItem(a: T, b: T): boolean;
  /** The callbacks below are stable: TreeView keeps the latest in a ref. */
  onKey(item: T, e: KeyEvent): void;
  onToggle(item: T): void;
  onPress(item: T): void;
  onFocusRow(key: string): void;
  rowRef(key: string, el: Element | null): void;
  render(item: T): ReactNode;
}

function RowView<T extends TreeItem>({ item, label, testID, tabStop, selected, current, rtl, dimmed, onKey, onToggle, onPress, onFocusRow, rowRef, render }: RowProps<T>) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary, true);
  return (
    <Pressable
      testID={testID}
      ref={((el: Element | null) => rowRef(item.key, el)) as React.Ref<never>}
      role="treeitem"
      accessibilityLabel={label}
      aria-level={item.level}
      aria-setsize={item.setSize}
      aria-posinset={item.posInSet}
      aria-expanded={item.expandable ? item.expanded : undefined}
      aria-selected={selected}
      aria-current={current ? "page" : undefined}
      accessibilityState={{ selected, ...(item.expandable ? { expanded: item.expanded } : {}) }}
      tabIndex={tabStop ? 0 : -1}
      focusable
      onFocus={(e: { target?: unknown; currentTarget?: unknown }) => {
        // A focus that bubbled up from one of the row's buttons is not the row's.
        if (e?.target !== undefined && e.target !== e.currentTarget) return;
        ring.onFocus();
        onFocusRow(item.key);
      }}
      onBlur={ring.onBlur}
      onKeyDown={(e: KeyEvent) => onKey(item, e)}
      onPress={() => onPress(item)}
      style={({ hovered, pressed }: { hovered?: boolean; pressed: boolean }) => [
        { flexDirection: "row", alignItems: "center", minHeight: LIST_ROW_MIN_HEIGHT, paddingStart: spacing.xs + (item.level - 1) * spacing.md, paddingEnd: spacing.xs, borderRadius: shape.small, opacity: dimmed ? 0.6 : 1 },
        selected || current ? { backgroundColor: theme.colors.primaryContainer } : pressed || hovered ? { backgroundColor: stateLayer(theme.colors.onSurface, pressed ? state.opacity.pressed : state.opacity.hover) } : null,
        ring.style,
      ]}
    >
      {item.level > 1 ? (
        // Under the parent's chevron; rows touch, so the lines join into one (R-DENS-2).
        <View testID="tree-guide" style={{ position: "absolute", start: spacing.xs + (item.level - 2) * spacing.md + spacing.sm, top: 0, bottom: 0, width: 1, backgroundColor: theme.colors.outlineVariant }} />
      ) : null}
      {item.expandable ? (
        // The pointer's way to open and close a row. The keyboard has Left and Right, and assistive
        // technology reads `aria-expanded`, so it is hidden from both.
        <Pressable testID="tree-toggle" role="none" focusable={false} tabIndex={-1} aria-hidden accessibilityElementsHidden importantForAccessibility="no-hide-descendants" onPress={() => onToggle(item)} style={{ width: 24, height: 24, alignItems: "center", justifyContent: "center" }}>
          <Icon source={item.expanded ? "chevron-down" : rtl ? "chevron-left" : "chevron-right"} size={20} color={theme.colors.onSurfaceVariant} />
        </Pressable>
      ) : (
        <View style={{ width: 24 }} />
      )}
      {render(item)}
    </Pressable>
  );
}

const Row = React.memo(
  RowView,
  (a, b) => a.sameItem(a.item, b.item) && a.label === b.label && a.testID === b.testID && a.tabStop === b.tabStop && a.selected === b.selected && a.current === b.current && a.rtl === b.rtl && a.dimmed === b.dimmed && a.deps === b.deps,
) as typeof RowView;

const same = (a: unknown, b: unknown) => a === b;

export function TreeView<T extends TreeItem>({ label, items, onExpand, onActivate, renderItem, labelOf, itemTestID, selectedKey, currentKey, dimmed, sameItem = same, deps, rtl: rtlProp, testID }: TreeViewProps<T>) {
  const documentRtl = useIsRtl();
  const rtl = rtlProp ?? documentRtl;
  const [focusKey, setFocusKey] = useState<string | undefined>(undefined);
  const refs = useRef(new Map<string, Element>());
  const parents = useRef(new Map<string, string | undefined>());
  const pending = useRef<string | undefined>(undefined);
  const shown = new Set(items.map((i) => i.key));
  for (const i of items) parents.current.set(i.key, i.parentKey);
  const wanted = focusKey ?? [selectedKey, currentKey].find((k) => k !== undefined && shown.has(k));
  const stop = survivor(wanted, shown, parents.current, items[0]?.key);

  // The focused row went away (filtered out, its parent closed elsewhere, removed): the keyboard goes to
  // its nearest shown ancestor.
  useEffect(() => {
    if (focusKey !== undefined && !shown.has(focusKey) && stop !== undefined) {
      const doc = (refs.current.values().next().value as Element | undefined)?.ownerDocument;
      setFocusKey(stop);
      if (doc && (doc.activeElement === doc.body || doc.activeElement === null)) pending.current = stop;
    }
  });
  useEffect(() => {
    if (pending.current === undefined) return;
    const el = refs.current.get(pending.current);
    pending.current = undefined;
    el?.focus?.();
  });

  const move = (key: string | undefined) => {
    if (key === undefined) return;
    setFocusKey(key);
    const el = refs.current.get(key);
    if (el) el.focus?.();
    else pending.current = key;
  };

  const onKey = (item: T, e: KeyEvent) => {
    const { key, shiftKey, altKey, ctrlKey, metaKey } = e.nativeEvent;
    const onRow = e.target === undefined || e.target === e.currentTarget;
    if (!onRow) {
      // On one of the row's buttons: Escape goes back to the row; other keys are the button's.
      if (key === "Escape") {
        e.preventDefault?.();
        e.stopPropagation?.();
        move(item.key);
      }
      return;
    }
    if (altKey || ctrlKey || metaKey) return;
    const at = items.findIndex((i) => i.key === item.key);
    const forward = rtl ? "ArrowLeft" : "ArrowRight";
    const back = rtl ? "ArrowRight" : "ArrowLeft";
    let handled = true;
    if (key === "ArrowDown") move(items[Math.min(items.length - 1, at + 1)]?.key);
    else if (key === "ArrowUp") move(items[Math.max(0, at - 1)]?.key);
    else if (key === "Home") move(items[0]?.key);
    else if (key === "End") move(items.at(-1)?.key);
    else if (key === forward) {
      if (item.expandable && !item.expanded) onExpand(item.key, true);
      else if (item.expandable) move(items[at + 1]?.key);
    } else if (key === back) {
      if (item.expandable && item.expanded) onExpand(item.key, false);
      else if (item.parentKey !== undefined) move(item.parentKey);
    } else if (key === "Enter" && Platform.OS !== "web") onActivate(item);
    // On the web the row's Pressable presses on Enter itself (react-native-web's PressResponder): handling
    // it here too would activate twice, and a second toggle undoes the first.
    else if ((key === "F10" && shiftKey) || key === "ContextMenu") {
      const action = refs.current.get(item.key)?.querySelector?.(ROW_ACTION);
      if (action) action.focus?.();
      else handled = false;
    } else handled = false;
    if (handled) e.preventDefault?.();
  };

  // Rows are memoised: they call the latest handlers through this ref.
  const latest = useRef({ onKey, onActivate, onExpand, renderItem });
  latest.current = { onKey, onActivate, onExpand, renderItem };
  const stable = useRef({
    onKey: (item: T, e: KeyEvent) => latest.current.onKey(item, e),
    // A click on the chevron (out of the tab order) puts the keyboard on its row, so the keys go on working.
    onToggle: (item: T) => {
      setFocusKey(item.key);
      refs.current.get(item.key)?.focus?.();
      latest.current.onExpand(item.key, !item.expanded);
    },
    onPress: (item: T) => {
      setFocusKey(item.key);
      latest.current.onActivate(item);
    },
    render: (item: T) => latest.current.renderItem(item),
    rowRef: (key: string, el: Element | null) => {
      if (el) refs.current.set(key, el);
      else refs.current.delete(key);
    },
  }).current;

  return (
    <View testID={testID} role={"tree" as never} accessibilityLabel={label} aria-label={label}>
      {items.map((item) => (
        <Row
          key={item.key}
          item={item}
          label={labelOf?.(item)}
          testID={itemTestID?.(item) ?? "tree-item"}
          tabStop={item.key === stop}
          selected={item.key === selectedKey}
          current={item.key === currentKey}
          rtl={rtl}
          dimmed={dimmed?.(item) ?? false}
          deps={deps}
          sameItem={sameItem}
          onKey={stable.onKey}
          onToggle={stable.onToggle}
          onPress={stable.onPress}
          onFocusRow={setFocusKey}
          rowRef={stable.rowRef}
          render={stable.render}
        />
      ))}
    </View>
  );
}
