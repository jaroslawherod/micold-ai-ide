// A keyboard tree (2174 FR-019, FR-035, FR-036; contracts/client-ui.md TreeView; WAI-ARIA tree pattern):
// `role="tree"` over flat `treeitem` rows carrying `aria-level`, `aria-expanded`, `aria-setsize` and
// `aria-posinset`. One roving tab stop: Up/Down move between shown rows, Right opens a row or moves to
// its first child, Left closes it or moves to its parent, Home/End go to the ends, Enter activates;
// Left and Right swap under a right-to-left locale. A row's own buttons are out of the tab order:
// Shift+F10 (or the context-menu key) moves to the first of them, Escape back to the row.
import React, { useEffect, useRef, useState, type ReactNode } from "react";
import { I18nManager, Pressable, View } from "react-native";
import { useTheme } from "react-native-paper";
import { useFocusRing } from "../platform/focusRing";
import { spacing } from "../theme/tokens.generated";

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
  /** Greyed rows (still focusable). */
  dimmed?(item: T): boolean;
  /** Mirrors Left and Right; the locale's direction by default. */
  rtl?: boolean;
  testID?: string;
}

type Element = {
  focus?: () => void;
  querySelector?: (s: string) => Element | null;
  ownerDocument?: { activeElement: unknown; body: unknown };
};
type KeyEvent = {
  nativeEvent: {
    key: string;
    shiftKey?: boolean;
    altKey?: boolean;
    ctrlKey?: boolean;
    metaKey?: boolean;
  };
  preventDefault?: () => void;
  stopPropagation?: () => void;
  target?: unknown;
  currentTarget?: unknown;
};

/** The key that takes the tab stop when `key` is gone: its nearest shown ancestor, else the first row. */
function survivor(
  key: string | undefined,
  shown: ReadonlySet<string>,
  parents: ReadonlyMap<string, string | undefined>,
  first: string | undefined,
): string | undefined {
  let at = key;
  const seen = new Set<string>();
  while (at !== undefined && !shown.has(at) && !seen.has(at)) {
    seen.add(at);
    at = parents.get(at);
  }
  return at !== undefined && shown.has(at) ? at : first;
}

const ROW_ACTION = 'button, [role="button"], [role="link"]';

function Row<T extends TreeItem>({
  item,
  label,
  testID,
  tabStop,
  selected,
  dimmed,
  onKey,
  onPress,
  onFocusRow,
  rowRef,
  children,
}: {
  item: T;
  label?: string;
  testID: string;
  tabStop: boolean;
  selected: boolean;
  dimmed: boolean;
  onKey(item: T, e: KeyEvent): void;
  onPress(item: T): void;
  onFocusRow(key: string): void;
  rowRef(el: Element | null): void;
  children: ReactNode;
}) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  return (
    <Pressable
      testID={testID}
      ref={rowRef as React.Ref<never>}
      role="treeitem"
      accessibilityLabel={label}
      aria-level={item.level}
      aria-setsize={item.setSize}
      aria-posinset={item.posInSet}
      aria-expanded={item.expandable ? item.expanded : undefined}
      aria-selected={selected}
      accessibilityState={{
        selected,
        ...(item.expandable ? { expanded: item.expanded } : {}),
      }}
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
      style={[
        {
          flexDirection: "row",
          alignItems: "center",
          minHeight: 40,
          paddingStart: spacing.sm + (item.level - 1) * spacing.md,
          paddingEnd: spacing.xs,
          borderRadius: 20,
          opacity: dimmed ? 0.6 : 1,
        },
        selected ? { backgroundColor: theme.colors.secondaryContainer } : null,
        ring.style,
      ]}
    >
      {children}
    </Pressable>
  );
}

export function TreeView<T extends TreeItem>({
  label,
  items,
  onExpand,
  onActivate,
  renderItem,
  labelOf,
  itemTestID,
  selectedKey,
  dimmed,
  rtl = I18nManager.isRTL,
  testID,
}: TreeViewProps<T>) {
  const [focusKey, setFocusKey] = useState<string | undefined>(undefined);
  const refs = useRef(new Map<string, Element>());
  const parents = useRef(new Map<string, string | undefined>());
  const pending = useRef<string | undefined>(undefined);
  const shown = new Set(items.map((i) => i.key));
  for (const i of items) parents.current.set(i.key, i.parentKey);
  const wanted =
    focusKey ??
    (selectedKey !== undefined && shown.has(selectedKey)
      ? selectedKey
      : undefined);
  const stop = survivor(wanted, shown, parents.current, items[0]?.key);

  // The focused row went away (filtered out, its parent closed elsewhere, removed): the keyboard goes to
  // its nearest shown ancestor.
  useEffect(() => {
    if (focusKey !== undefined && !shown.has(focusKey) && stop !== undefined) {
      const doc = (refs.current.values().next().value as Element | undefined)
        ?.ownerDocument;
      setFocusKey(stop);
      if (doc && (doc.activeElement === doc.body || doc.activeElement === null))
        pending.current = stop;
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
    if (key === "ArrowDown")
      move(items[Math.min(items.length - 1, at + 1)]?.key);
    else if (key === "ArrowUp") move(items[Math.max(0, at - 1)]?.key);
    else if (key === "Home") move(items[0]?.key);
    else if (key === "End") move(items.at(-1)?.key);
    else if (key === forward) {
      if (item.expandable && !item.expanded) onExpand(item.key, true);
      else if (item.expandable) move(items[at + 1]?.key);
    } else if (key === back) {
      if (item.expandable && item.expanded) onExpand(item.key, false);
      else if (item.parentKey !== undefined) move(item.parentKey);
    } else if (key === "Enter") onActivate(item);
    else if ((key === "F10" && shiftKey) || key === "ContextMenu") {
      const action = refs.current.get(item.key)?.querySelector?.(ROW_ACTION);
      if (action) action.focus?.();
      else handled = false;
    } else handled = false;
    if (handled) e.preventDefault?.();
  };

  return (
    <View
      testID={testID}
      role={"tree" as never}
      accessibilityLabel={label}
      aria-label={label}
    >
      {items.map((item) => (
        <Row
          key={item.key}
          item={item}
          label={labelOf?.(item)}
          testID={itemTestID?.(item) ?? "tree-item"}
          tabStop={item.key === stop}
          selected={item.key === selectedKey}
          dimmed={dimmed?.(item) ?? false}
          onKey={onKey}
          onPress={(i) => {
            setFocusKey(i.key);
            onActivate(i);
          }}
          onFocusRow={setFocusKey}
          rowRef={(el) => {
            if (el) refs.current.set(item.key, el);
            else refs.current.delete(item.key);
          }}
        >
          {renderItem(item)}
        </Row>
      ))}
    </View>
  );
}
