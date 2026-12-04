// The Claude plan usage of one online daemon in the status bar (#2061 M6c2, T257): its headline
// window and when it resets, read from the daemon every minute. A window at or over the daemon's
// warning threshold shows in the error colour with a note, so the warning does not rest on colour
// alone. The accessible label and the web tooltip list every window; a window past its reset is left out.
import React, { useEffect, useState } from "react";
import { Platform } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { Daemon, PlanUsage, PlanWindow } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT, useTranslator } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";

/** How often the daemon is asked again. */
export const PLAN_USAGE_REFRESH_MS = 60_000;

const NAMES: Readonly<Record<string, MessageId>> = { five_hour: "status.plan.fiveHour", seven_day: "status.plan.weekly" };

/** The whole percent, rounded half up, as the desktop's indicator reads it. */
export function percentOf(window: PlanWindow): number {
  return Math.floor((window.usedTenths + 5) / 10);
}

/** The latest usage the daemon holds, asked again every minute while `active`; `null` while there is none or the daemon cannot answer. */
function usePlanUsage(daemon: Daemon["id"], active: boolean): PlanUsage | null {
  const { orchestrator } = useApi();
  const [usage, setUsage] = useState<PlanUsage | null>(null);
  useEffect(() => {
    if (!active) return undefined;
    let current = true;
    const read = () => {
      orchestrator.getPlanUsage(daemon).then(
        (next) => current && setUsage(next),
        () => current && setUsage(null),
      );
    };
    read();
    const timer = setInterval(read, PLAN_USAGE_REFRESH_MS);
    return () => {
      current = false;
      clearInterval(timer);
    };
  }, [orchestrator, daemon, active]);
  return usage;
}

export function PlanUsageStatus({ daemon, showDaemon }: { daemon: Daemon; showDaemon: boolean }) {
  const t = useT();
  const { locale } = useTranslator();
  const theme = useTheme();
  const usage = usePlanUsage(daemon.id, daemon.status === "online");
  if (!usage) return null;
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
  const nameOf = (w: PlanWindow) => (NAMES[w.key] ? t(NAMES[w.key]!) : w.name);
  const warns = (w: PlanWindow) => w.usedTenths >= usage.warnPercent * 10;
  const line = (w: PlanWindow) => [t("status.plan.window", { window: nameOf(w), percent: percentOf(w) }), warns(w) ? t("status.plan.warn") : null, resets(w)].filter(Boolean).join(" · ");

  const headline = windows[Math.min(usage.headline, windows.length - 1)]!;
  const warning = windows.some(warns);
  const text = showDaemon ? t("status.plan.daemon", { daemon: daemon.name, text: line(headline) }) : line(headline);
  const all = windows.map(line).join("; ");
  const label = `${t("status.plan.label")}: ${showDaemon ? `${daemon.name}: ` : ""}${all}`;
  const element = (
    <Text
      testID={`status-bar-plan-${daemon.id}`}
      variant="labelSmall"
      accessibilityLabel={label}
      style={{ color: warning ? theme.colors.error : theme.colors.onSurfaceVariant, fontWeight: warning ? "bold" : "normal" }}
    >
      {text}
    </Text>
  );
  // react-native-web does not pass `title` on Text, so the web tooltip is a plain element around it.
  return Platform.OS === "web" ? React.createElement("div", { title: label, style: { display: "contents" } }, element) : element;
}
