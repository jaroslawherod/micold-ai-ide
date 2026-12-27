// The Claude plan usage of online daemons, for the status bar and the desk's status (#2061 M6c2, T257, #3030):
// how it is read and worded, and the status bar's element for one daemon, its headline
// window and when it resets, read from the daemon every minute. A window at or over the daemon's
// warning threshold shows in the error colour with a note, so the warning does not rest on colour
// alone. The accessible label and the web tooltip list every window; a window past its reset is left out.
import React, { useEffect, useRef, useState } from "react";
import { Platform, View } from "react-native";
import type { Daemon, PlanUsage, PlanWindow } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT, useTranslator } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { AppText } from "../../../ui/AppText";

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
  /** The headline window: its name, whole percent, and what follows them, the warning and the reset. */
  headline: { window: string; percent: number; after: string[]; line: string };
  /** Every window's line, for hover and screen readers. */
  all: string;
  /** A window is at or over the daemon's warning level. */
  warning: boolean;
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
    return { window, percent, after, line: [t("status.plan.window", { window, percent }), ...after].join(" · ") };
  };
  const each = windows.map((w) => ({ percent: percentOf(w), warning: warns(w), line: read(w).line }));
  return { headline: read(windows[Math.min(usage.headline, windows.length - 1)]!), all: each.map((w) => w.line).join("; "), warning: windows.some(warns), windows: each };
}

/** The label that lists every window, after the daemon's name where there are several. */
export const planLabel = (t: Translate, all: string, daemon?: string): string => `${t("status.plan.label")}: ${daemon === undefined ? "" : `${daemon}: `}${all}`;

/** react-native-web does not pass `title` on Text, so the web tooltip is a plain element around it. */
export function Titled({ title, children }: { title: string; children: React.ReactElement }) {
  return Platform.OS === "web" ? React.createElement("div", { title, style: { display: "contents" } }, children) : children;
}

export function PlanUsageStatus({ daemon, showDaemon }: { daemon: Daemon; showDaemon: boolean }) {
  const t = useT();
  const { locale } = useTranslator();
  const usage = usePlanUsages(daemon.status === "online" ? [daemon.id] : []).get(daemon.id);
  const reading = usage ? planReading(t, locale, usage) : null;
  if (!reading) return null;
  const { line } = reading.headline;
  const label = planLabel(t, reading.all, showDaemon ? daemon.name : undefined);
  return (
    <Titled title={label}>
      <View testID={`status-bar-plan-${daemon.id}`} accessible accessibilityLabel={label}>
        <AppText role="caption" tone={reading.warning ? "danger" : "muted"}>
          {showDaemon ? t("status.plan.daemon", { daemon: daemon.name, text: line }) : line}
        </AppText>
      </View>
    </Titled>
  );
}
