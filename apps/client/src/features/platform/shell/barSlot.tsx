// The top bar's slot (3069, contracts/bar-slot.md): screens publish their parts of the bar, ContextBar
// alone reads them, so the bar rendering again never renders a page or a transcript. One store per
// AppShell; publishers are components inside its children.
import React, { createContext, useContext, useLayoutEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import type { OverflowMenuItem } from "../../../ui/OverflowMenu";
import type { StateTone } from "../../../ui/StateMark";
import { barState } from "./barState";

export type BarSource = "screen" | "session" | "run";

export interface BarStateMark {
  glyph: string;
  tone: StateTone;
  /** The state in words, translated. */
  label: string;
  pulse?: boolean;
  /** The state mark's test id. */
  testID?: string;
  /** Announced as it changes (`role="status"`). */
  live?: boolean;
}

export interface BarCrumb {
  label: string;
  testID: string;
  onPress?(): void;
  /** What the link is called as a menu entry, where the path is dropped; else `label`. */
  menuLabel?: string;
  /** Its icon there. */
  icon?: string;
}

export interface BarIdentity {
  /** The parts that lead to what is shown; given up first when room runs out. */
  path?: readonly BarCrumb[];
  /** The path in words, for a screen reader. */
  pathLabel?: string;
  title: string;
  titleTestID: string;
}

export interface BarViews {
  /** Tabs switch what is shown; filters narrow a list and collapse into one control. */
  kind: "tabs" | "filters";
  value: string;
  options: readonly { id: string; label: string; count?: number; testID: string }[];
  onChange(id: string): void;
  /** What is shown when `value` is none of the options: the collapsed control says it. */
  elsewhere?: string;
  /** What the one collapsed filter control is called; `name` is the chosen filter's label. */
  collapsedLabel?: string;
}

/** A short mark that stays in the bar (FR-010): read only, unreachable. */
export interface BarNote {
  testID: string;
  text: string;
  /** What a screen reader says in place of `text`, and the tooltip. */
  label?: string;
  /** Stands for the words on a phone, which has no room for them. */
  icon: string;
  tone: "muted" | "danger";
}

export interface BarPart {
  /** The coordinator's or session's id; a change closes open panels. */
  subject?: string;
  back?: { label: string; testID: string; onPress(): void };
  identity?: BarIdentity;
  state?: BarStateMark;
  /** The test id of whichever state the bar shows on this screen. */
  stateTestID?: string;
  /** `state` wins over the run's: a coordinator that is not running, on its own chat. */
  overridesRun?: boolean;
  views?: BarViews;
  notes?: readonly BarNote[];
  needs?: { count: number; label: string; onPress(): void };
  /** The control that hides and shows the screen's side column, where there is room for one. */
  side?: { label: string; onPress(): void };
  /** Cost and tool calls. */
  figures?: string;
  /** Panel content, plain props only: a popover's portal has no translator. */
  details?: ReactNode;
  menu?: readonly OverflowMenuItem[];
  menuLabel?: string;
  menuTestID?: string;
}

export type BarParts = Partial<Record<BarSource, BarPart>>;

/** The bar as merged from its sources. */
export interface Bar extends Omit<BarPart, "details" | "menu" | "overridesRun"> {
  details: ReactNode[];
  menu: readonly OverflowMenuItem[];
}

/** The menu's groups one after another, a line above each that has items before it (R-MENU-1). */
export function menuGroups(...groups: (readonly OverflowMenuItem[] | undefined)[]): OverflowMenuItem[] {
  return groups.reduce<OverflowMenuItem[]>((all, group = []) => all.concat(group.map((item, i) => (i === 0 && all.length ? { ...item, divider: true } : item))), []);
}

export function mergeBar({ screen, session, run }: BarParts): Bar {
  const details = [screen, session, run].flatMap((part, i) => (part?.details ? [<React.Fragment key={i}>{part.details}</React.Fragment>] : []));
  return {
    subject: screen?.subject ?? session?.subject,
    back: screen?.back ?? session?.back,
    identity: screen?.identity ?? session?.identity,
    state: barState({ screen, session, run }),
    stateTestID: screen?.stateTestID,
    views: screen?.views,
    notes: [...(screen?.notes ?? []), ...(session?.notes ?? [])],
    needs: screen?.needs,
    side: screen?.side,
    figures: run?.figures,
    details,
    menu: menuGroups(session?.menu, screen?.menu),
    menuLabel: screen?.menuLabel ?? session?.menuLabel,
    menuTestID: screen?.menuTestID ?? session?.menuTestID,
  };
}

class BarStore {
  private entries = new Map<BarSource, { owner: object; part: BarPart }>();
  private snapshot: BarParts = {};
  private listeners = new Set<() => void>();

  private changed() {
    this.snapshot = Object.fromEntries([...this.entries].map(([source, e]) => [source, e.part]));
    this.listeners.forEach((l) => l());
  }
  publish(source: BarSource, owner: object, part: BarPart | null) {
    if (!part) return this.remove(source, owner);
    this.entries.set(source, { owner, part });
    this.changed();
  }
  remove(source: BarSource, owner: object) {
    if (this.entries.get(source)?.owner !== owner) return;
    this.entries.delete(source);
    this.changed();
  }
  subscribe = (listener: () => void) => {
    this.listeners.add(listener);
    return () => void this.listeners.delete(listener);
  };
  read = () => this.snapshot;
}

const Context = createContext<BarStore | null>(null);

export function BarProvider({ children }: { children: ReactNode }) {
  const [store] = useState(() => new BarStore());
  return <Context.Provider value={store}>{children}</Context.Provider>;
}

let warned = false;

/** Publishes `part` as `source`'s with each commit, and takes it back on unmount. */
export function useBarPart(source: BarSource, part: BarPart | null): void {
  const store = useContext(Context);
  const owner = useRef({}).current;
  useLayoutEffect(() => {
    if (store) return store.publish(source, owner, part);
    if (__DEV__ && !warned) {
      warned = true;
      console.warn(`useBarPart("${source}") has no BarProvider above it: the bar stays empty.`);
    }
  });
  useLayoutEffect(() => () => store?.remove(source, owner), [store, source, owner]);
}

const EMPTY: BarParts = {};
const nothing = () => () => {};

/** The merged bar; ContextBar's alone. */
export function useBar(): Bar {
  const store = useContext(Context);
  const read = store?.read ?? (() => EMPTY);
  return mergeBar(useSyncExternalStore(store?.subscribe ?? nothing, read, read));
}
