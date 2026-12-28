// The kit's tabs (#3109): `AppTabs`, a row of tabs with the selected one underlined, and `AppTabPanel`, the
// place its content shows in. The row is one tab stop; the arrows, Home and End move the focus only, so a
// tab passed on the way is not opened, and Enter or Space opens (manual activation). The row scrolls
// sideways when it does not fit and keeps the selected tab in view. A panel that is not shown stays mounted,
// so what was typed in it stays, and is out of view, focus and speech. Each panel scrolls by itself and
// comes back where it was left.
import React, { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { Pressable, ScrollView } from "react-native";
import { useTheme } from "react-native-paper";
import { useIsRtl } from "../platform/direction";
import { useFocusRing } from "../platform/focusRing";
import { reveal, type Measurable } from "../platform/reveal";
import { ShownContext } from "../platform/shown";
import { useLayout } from "../theme/layout";
import { spacing } from "../theme/tokens.generated";
import { AppText } from "./AppText";

export interface AppTab<Id extends string> {
  id: Id;
  label: string;
}

export interface AppTabsProps<Id extends string> {
  tabs: readonly AppTab<Id>[];
  /** Undefined when what is shown has no tab. */
  selected: Id | undefined;
  onSelect(id: Id): void;
  /** The row's accessible name. */
  label: string;
  /** Ties the row to its `AppTabPanel`s: the same on both, and one of a kind on the page. */
  idPrefix: string;
  /** The tabs' testIDs are `<prefix><id>`. */
  testIDPrefix?: string;
  testID?: string;
}

const tabId = (prefix: string, id: string) => `${prefix}-tab-${id}`;
const panelId = (prefix: string, id: string) => `${prefix}-panel-${id}`;

type KeyEvent = { nativeEvent: { key: string; repeat?: boolean; altKey?: boolean; ctrlKey?: boolean; metaKey?: boolean }; preventDefault?: () => void };
type TabElement = Measurable & { focus?: () => void };

export function AppTabs<Id extends string>({ tabs, selected, onSelect, label, idPrefix, testIDPrefix = "tab-", testID }: AppTabsProps<Id>) {
  const rtl = useIsRtl();
  const elements = useRef(new Map<Id, TabElement>());
  const [focused, setFocused] = useState<Id | undefined>(undefined);
  // The one tab stop: the focused tab while the focus is in the row, so the next Tab leaves it; else the selected one.
  const has = (id: Id | undefined) => tabs.some((tab) => tab.id === id);
  const stop = has(focused) ? focused : has(selected) ? selected : tabs[0]?.id;
  const showSelected = () => {
    if (selected !== undefined) reveal(elements.current.get(selected) ?? null, "inline");
  };
  const show = useRef(showSelected);
  show.current = showSelected;
  useEffect(() => show.current(), [selected]);
  const onKey = (at: number, e: KeyEvent) => {
    const { key, repeat, altKey, ctrlKey, metaKey } = e.nativeEvent;
    if (altKey || ctrlKey || metaKey) return;
    // The browser presses a tab on Enter by itself, on Space it does not.
    if (key === " ") {
      e.preventDefault?.();
      if (!repeat) onSelect(tabs[at]!.id);
      return;
    }
    const last = tabs.length - 1;
    const step = { [rtl ? "ArrowLeft" : "ArrowRight"]: at === last ? 0 : at + 1, [rtl ? "ArrowRight" : "ArrowLeft"]: at === 0 ? last : at - 1, Home: 0, End: last }[key];
    if (step === undefined) return;
    e.preventDefault?.();
    const to = tabs[step]!.id;
    setFocused(to);
    elements.current.get(to)?.focus?.();
  };
  return (
    <ScrollView
      horizontal
      testID={testID}
      role="tablist"
      accessibilityLabel={label}
      aria-label={label}
      // Firefox makes a row that scrolls a tab stop of its own.
      tabIndex={-1}
      showsHorizontalScrollIndicator={false}
      onLayout={() => show.current()}
      onContentSizeChange={() => show.current()}
      style={{ flexGrow: 0, flexShrink: 0 }}
      contentContainerStyle={{ gap: spacing.sm, paddingHorizontal: spacing.md }}
    >
      {tabs.map((tab, i) => (
        <Tab
          key={tab.id}
          id={tabId(idPrefix, tab.id)}
          controls={panelId(idPrefix, tab.id)}
          label={tab.label}
          selected={tab.id === selected}
          tabStop={tab.id === stop}
          testID={`${testIDPrefix}${tab.id}`}
          onPress={() => onSelect(tab.id)}
          onKey={(e) => onKey(i, e)}
          onFocus={() => setFocused(tab.id)}
          onBlur={() => setFocused((id) => (id === tab.id ? undefined : id))}
          elementRef={(el) => (el ? elements.current.set(tab.id, el) : elements.current.delete(tab.id))}
        />
      ))}
    </ScrollView>
  );
}

type FocusEvent = { target: unknown; currentTarget: unknown };
/** The focus came by the keyboard: a press focuses a tab or a panel too, and a ring then would hide the selected tab's line. */
const byKeyboard = ({ target }: FocusEvent) => (target as { matches?: (selector: string) => boolean } | null | undefined)?.matches?.(":focus-visible") ?? true;

/** The touch target (R-DENS-1) and the selected tab's line. */
const TAB_HEIGHT = 40;
const TAB_LINE = 2;

interface TabProps {
  id: string;
  /** The panel's id: named by the selected tab only, no other is sure to have a panel. */
  controls: string;
  label: string;
  selected: boolean;
  tabStop: boolean;
  testID: string;
  onPress(): void;
  onKey(e: KeyEvent): void;
  onFocus(): void;
  onBlur(): void;
  elementRef(el: TabElement | null): void;
}

function Tab({ id, controls, label, selected, tabStop, testID, onPress, onKey, onFocus, onBlur, elementRef }: TabProps) {
  const { colors } = useTheme();
  const ring = useFocusRing(colors.primary);
  return (
    <Pressable
      ref={elementRef as React.Ref<never>}
      id={id}
      testID={testID}
      role="tab"
      accessibilityLabel={label}
      aria-selected={selected}
      {...(selected ? { "aria-controls": controls } : {})}
      tabIndex={tabStop ? 0 : -1}
      onPress={onPress}
      onKeyDown={onKey}
      onFocus={(e) => {
        if (byKeyboard(e)) ring.onFocus();
        onFocus();
      }}
      onBlur={() => {
        ring.onBlur();
        onBlur();
      }}
      style={[
        { minHeight: TAB_HEIGHT, justifyContent: "center", paddingHorizontal: spacing.xs, borderBottomWidth: TAB_LINE, borderBottomColor: selected ? colors.primary : "transparent" },
        ring.style,
        // Inside the tab: the row clips what is drawn around it.
        ring.style ? { outlineOffset: -TAB_LINE } : null,
      ]}
    >
      <AppText role={selected ? "bodyStrong" : "body"} tone={selected ? "default" : "muted"} numberOfLines={1}>
        {label}
      </AppText>
    </Pressable>
  );
}

export interface AppTabPanelProps<Id extends string> {
  /** Its tab's id. */
  id: Id;
  /** The `idPrefix` of its `AppTabs`. */
  idPrefix: string;
  shown: boolean;
  /** Its accessible name when it has no tab; its tab names it otherwise. */
  label?: string;
  children: ReactNode;
  testID?: string;
}

/** How often the panel notes where it is scrolled to, in ms. */
const SCROLL_NOTE_MS = 16;

export function AppTabPanel<Id extends string>({ id, idPrefix, shown, label, children, testID }: AppTabPanelProps<Id>) {
  const { colors } = useTheme();
  const { wide } = useLayout();
  const ring = useFocusRing(colors.primary);
  const scroll = useRef<React.ComponentRef<typeof ScrollView>>(null);
  // Browsers do not agree on keeping the offset of a hidden element, so the panel keeps it.
  const offset = useRef(0);
  // The end of a scroll is told up to 100 ms late, to the handler of then: a panel hidden since is at 0.
  const visible = useRef(shown);
  useLayoutEffect(() => {
    visible.current = shown;
    if (shown && offset.current > 0) scroll.current?.scrollTo({ y: offset.current, animated: false });
  }, [shown]);
  return (
    <ScrollView
      ref={scroll}
      id={panelId(idPrefix, id)}
      testID={testID}
      role="tabpanel"
      {...(label === undefined ? { "aria-labelledby": tabId(idPrefix, id) } : { accessibilityLabel: label, "aria-label": label })}
      // One rule for every browser: some make a scroller a tab stop, and a panel may hold no control.
      tabIndex={0}
      // Its own focus only: a control's inside it bubbles to here.
      onFocus={(e) => (e.target === e.currentTarget && byKeyboard(e) ? ring.onFocus() : undefined)}
      onBlur={ring.onBlur}
      onScroll={(e) => {
        if (visible.current) offset.current = e.nativeEvent.contentOffset.y;
      }}
      scrollEventThrottle={SCROLL_NOTE_MS}
      style={[{ flex: 1, display: shown ? "flex" : "none" }, ring.style, ring.style ? { outlineOffset: -TAB_LINE } : null]}
      contentContainerStyle={{ padding: wide ? spacing.lg : spacing.sm, gap: spacing.lg }}
    >
      <ShownContext.Provider value={shown}>{children}</ShownContext.Provider>
    </ScrollView>
  );
}
