// The Claude plan usage of online daemons, for the status at the sidebar's foot (#2061 M6c2, T257, #3030):
// how it is read, every minute, and worded. A window at or over the daemon's warning threshold carries a
// note, so the warning does not rest on colour alone; a window past its reset is left out.
import React, { useEffect, useRef, useState } from "react";
import { Platform } from "react-native";
import type { Daemon, PlanUsage, PlanWindow } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";

type Translate = ReturnType<typeof useT>;

/** How often the daemon is asked again. */
export const PLAN_USAGE_REFRESH_MS = 60_000;

const NAMES: Readonly<Record<string, MessageId>> = { five_hour: "status.plan.fiveHour", seven_day: "status.plan.weekly" };

/** The whole percent, rounded half up. */
export function percentOf(window: PlanWindow): number {
  return Math.floor((window.usedTenths + 5) / 10);
}

type Usages = ReadonlyMap<Daemon["id"], PlanUsage>;
const NOTHING: Usages = new Map();

const without = (held: Usages, id: Daemon["id"]): Usages => {
  if (!held.has(id)) return held;
  const next = new Map(held);
  next.delete(id);
  return next;
};

/** The latest usage of each of these daemons, each asked again every minute from when it was listed. One that has
 * none, cannot answer or is no longer listed is absent; the others keep their reading and their minute (#3030). */
export function usePlanUsages(ids: readonly Daemon["id"][]): Usages {
  const { orchestrator } = useApi();
  const [held, setHeld] = useState<Usages>(NOTHING);
  const running = useRef(new Map<Daemon["id"], () => void>());
  const listed = ids.join("\n");
  useEffect(() => {
    const readers = running.current;
    for (const [id, stop] of [...readers]) {
      if (ids.includes(id)) continue;
      stop();
      readers.delete(id);
      setHeld((now) => without(now, id));
    }
    for (const id of ids) {
      if (readers.has(id)) continue;
      let current = true;
      const read = () => {
        orchestrator.getPlanUsage(id).then(
          (next) => current && setHeld((now) => (next ? new Map(now).set(id, next) : without(now, id))),
          () => current && setHeld((now) => without(now, id)),
        );
      };
      read();
      const timer = setInterval(read, PLAN_USAGE_REFRESH_MS);
      readers.set(id, () => {
        current = false;
        clearInterval(timer);
      });
    }
  }, [orchestrator, listed]);
  // Another orchestrator, or the end: nothing read before counts.
  useEffect(() => {
    const readers = running.current;
    return () => {
      for (const stop of readers.values()) stop();
      readers.clear();
      setHeld(NOTHING);
    };
  }, [orchestrator]);
  return held;
}

/** A usage in words. */
export interface PlanReading {
  /** Every window's line, for hover and screen readers. */
  all: string;
  /** Each window not past its reset. */
  windows: { percent: number; warning: boolean; line: string }[];
}

/** `usage` in words, without the windows past their reset; null when none is left. */
export function planReading(t: Translate, locale: string, usage: PlanUsage): PlanReading | null {
  const nowSeconds = Date.now() / 1000;
  const windows = usage.windows.filter((w) => w.resetsAt === undefined || w.resetsAt > nowSeconds);
  if (windows.length === 0) return null;
  const resets = (w: PlanWindow): string | null => {
    if (w.resetsAt === undefined) return null;
    const at = new Date(w.resetsAt * 1000);
    const sameDay = at.toDateString() === new Date().toDateString();
    const time = at.toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
    return t("status.plan.resets", { time: sameDay ? time : `${at.toLocaleDateString(locale, { weekday: "short" })} ${time}` });
  };
  const warns = (w: PlanWindow) => w.usedTenths >= usage.warnPercent * 10;
  const read = (w: PlanWindow) => {
    const window = NAMES[w.key] ? t(NAMES[w.key]!) : w.name;
    const percent = percentOf(w);
    const after = [warns(w) ? t("status.plan.warn") : null, resets(w)].filter((x) => x !== null);
    return [t("status.plan.window", { window, percent }), ...after].join(" · ");
  };
  const each = windows.map((w) => ({ percent: percentOf(w), warning: warns(w), line: read(w) }));
  return { all: each.map((w) => w.line).join("; "), windows: each };
}

/** The one figure that stands for several windows: the highest of the warned ones, else of all; null of none. */
export function worstOf(windows: PlanReading["windows"]): { percent: number; warning: boolean } | null {
  const warned = windows.filter((w) => w.warning);
  const of = warned.length > 0 ? warned : windows;
  return of.length === 0 ? null : { percent: Math.max(...of.map((w) => w.percent)), warning: warned.length > 0 };
}

/** react-native-web does not pass `title` on Text, so the web tooltip is a plain element around it. */
export function Titled({ title, children }: { title: string; children: React.ReactElement }) {
  return Platform.OS === "web" ? React.createElement("div", { title, style: { display: "contents" } }, children) : children;
}
