// The desk's status (#3030 FR-008 to FR-010, 3069 FR-014 to FR-017): one line at the foot of the coordinator list,
// or one mark on the collapsed list's rail. A press on either opens the same panel: the connection, the daemons
// online and each plan reading once, however many daemons report it.
import React, { useState } from "react";
import { Pressable, View } from "react-native";
import { useTheme } from "react-native-paper";
import type { Daemon, DaemonId, PlanUsage } from "@micold/protocol";
import { useT, useTranslator } from "../../../i18n/IntlProvider";
import { useFocusRing } from "../../../platform/focusRing";
import { shape, spacing } from "../../../theme/tokens.generated";
import { AppPopover, AppText, StateMark } from "../../../ui";
import { AppIcon } from "../../../ui/AppIcon";
import { IconAction } from "../../../ui/IconAction";
import { planReading, Titled, usePlanUsages, type PlanReading } from "../../platform/navigation/PlanUsageStatus";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";

/** One plan reading and the daemons that report it. */
export interface PlanEntry {
  ids: DaemonId[];
  names: string[];
  reading: PlanReading;
}

/** The online daemons' readings, daemons with a reading written the same in one entry (FR-015). */
export function planEntries(daemons: readonly Pick<Daemon, "id" | "name">[], readings: ReadonlyMap<DaemonId, PlanReading>): PlanEntry[] {
  const entries = new Map<string, PlanEntry>();
  for (const d of daemons) {
    const reading = readings.get(d.id);
    if (!reading) continue;
    const held = entries.get(reading.all);
    if (held) {
      held.ids.push(d.id);
      held.names.push(d.name);
    } else entries.set(reading.all, { ids: [d.id], names: [d.name], reading });
  }
  return [...entries.values()];
}

/** The one percentage of the closed line (FR-014): the highest at or over its warning level, else the highest. */
export function closedPercent(entries: readonly PlanEntry[]): { percent: number; warning: boolean } | null {
  const windows = entries.flatMap((e) => e.reading.windows);
  const warned = windows.filter((w) => w.warning);
  const of = warned.length > 0 ? warned : windows;
  return of.length === 0 ? null : { percent: Math.max(...of.map((w) => w.percent)), warning: warned.length > 0 };
}

/** The panel's words, plain: a popover has no translator. */
export interface StatusPanelView {
  connection: string;
  /** "8 of 27 daemons online". */
  daemons?: string;
  plans: { id: string; title: string; names: string; lines: { text: string; warning: boolean }[] }[];
}

export interface DeskStatusView {
  state: "connected" | "warning" | "disconnected";
  connection: string;
  /** "8 of 27", once there is a snapshot to count. */
  daemons?: string;
  /** "Plan 9%", once there is a reading; a warning says so in words. */
  plan?: { text: string; warning: boolean };
  /** The whole status, one line per part. */
  words: string;
  panel: StatusPanelView;
}

const NONE: Daemon[] = [];

/** The status of this moment. Not connected it is only that: the counts and readings would be old. */
export function useDeskStatus(): DeskStatusView {
  const t = useT();
  const { locale } = useTranslator();
  const connected = useSnapshot((s) => s.connection.kind === "connected");
  const all = useSnapshot((s) => s.snapshot?.daemons);
  const online = connected ? (all ?? NONE).filter((d) => d.status === "online") : NONE;
  const usages: ReadonlyMap<DaemonId, PlanUsage> = usePlanUsages(online.map((d) => d.id));
  const readings = new Map(
    [...usages].flatMap(([id, usage]) => {
      const reading = planReading(t, locale, usage);
      return reading ? [[id, reading] as const] : [];
    }),
  );
  const entries = planEntries(online, readings);
  const headline = closedPercent(entries);
  const connection = t(connected ? "status.connected" : "status.disconnected");
  const counts = connected && all ? { online: online.length, total: all.length } : null;
  const plan = headline
    ? { text: [t("status.line.plan", { percent: headline.percent }), headline.warning ? t("status.plan.warn") : null].filter((x) => x !== null).join(" · "), warning: headline.warning }
    : null;
  return {
    state: !connected ? "disconnected" : headline?.warning ? "warning" : "connected",
    connection,
    ...(counts ? { daemons: t("status.line.daemons", counts) } : {}),
    ...(plan ? { plan } : {}),
    words: [
      [connection, counts ? t("status.list.daemons", counts) : null].filter((x) => x !== null).join(" · "),
      ...entries.map((e) => `${e.names.join(", ")}: ${e.reading.all}`),
    ].join("\n"),
    panel: {
      connection,
      ...(counts ? { daemons: t("status.panel.daemons", counts) } : {}),
      plans: entries.map((e) => ({
        id: e.ids[0]!,
        title: t("status.panel.plan", { count: e.names.length, name: e.names[0]! }),
        names: e.names.join(", "),
        lines: e.reading.windows.map((w) => ({ text: w.line, warning: w.warning })),
      })),
    },
  };
}

function StatusPanel({ panel }: { panel: StatusPanelView }) {
  return (
    <View testID="desk-status-panel" style={{ gap: spacing.sm }}>
      <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "space-between", gap: spacing.sm }}>
        <AppText role="bodyStrong" testID="desk-status-panel-connection">
          {panel.connection}
        </AppText>
        {panel.daemons ? (
          <AppText role="caption" tone="muted" testID="desk-status-panel-daemons">
            {panel.daemons}
          </AppText>
        ) : null}
      </View>
      {panel.plans.map((p) => (
        <Titled key={p.id} title={p.names}>
          <View testID={`desk-status-plan-${p.id}`} role="group" accessibilityLabel={`${p.title}: ${p.names}`} style={{ gap: spacing.xs }}>
            <AppText role="caption" tone="muted">
              {p.title}
            </AppText>
            {p.lines.map((line) => (
              <AppText key={line.text} role="caption" tone={line.warning ? "danger" : "default"}>
                {line.text}
              </AppText>
            ))}
          </View>
        </Titled>
      ))}
    </View>
  );
}

/** The status under "All sessions": one line that opens the panel. */
export function DeskStatus({ status }: { status: DeskStatusView }) {
  const t = useT();
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const [hover, setHover] = useState(false);
  const off = status.state === "disconnected";
  const label = `${t("status.label")}: ${[status.connection, status.daemons, status.plan?.text].filter((x) => x !== undefined).join(" · ")}`;
  return (
    <View testID="desk-status" role="group" accessibilityLabel={t("status.label")} style={{ paddingHorizontal: spacing.sm }}>
      <AppPopover
        label={t("status.label")}
        testID="desk-status-popover"
        anchor={({ ref, open, expanded }) => (
          <Pressable
            ref={ref}
            testID="desk-status-line"
            accessibilityRole="button"
            accessibilityLabel={label}
            accessibilityState={{ expanded }}
            aria-expanded={expanded}
            onPress={open}
            onHoverIn={() => setHover(true)}
            onHoverOut={() => setHover(false)}
            onFocus={ring.onFocus}
            onBlur={ring.onBlur}
            style={[
              { minHeight: 36, flexDirection: "row", alignItems: "center", gap: spacing.sm, paddingHorizontal: spacing.sm, borderRadius: shape.small, backgroundColor: hover || expanded ? theme.colors.surfaceVariant : "transparent" },
              ring.style,
            ]}
          >
            <StateMark glyph={off ? "○" : "●"} tone={off ? "error" : "success"} label={status.connection} textTestID="desk-status-connection" />
            {status.daemons ? (
              <AppText role="caption" tone="muted" testID="desk-status-daemons" numberOfLines={1}>
                {status.daemons}
              </AppText>
            ) : null}
            <View style={{ flex: 1, minWidth: 0, alignItems: "flex-end" }}>
              {status.plan ? (
                <AppText role="caption" tone={status.plan.warning ? "danger" : "muted"} testID="desk-status-plan" numberOfLines={1}>
                  {status.plan.text}
                </AppText>
              ) : null}
            </View>
            <AppIcon name="chevron-up" size={20} color={theme.colors.onSurfaceVariant} />
          </Pressable>
        )}
      >
        <StatusPanel panel={status.panel} />
      </AppPopover>
    </View>
  );
}

const MARK = {
  connected: { icon: "lan-connect", tone: "default" },
  warning: { icon: "alert-outline", tone: "danger" },
  disconnected: { icon: "lan-disconnect", tone: "danger" },
} as const;

/** The status on the rail: its tip says all of it, and a press opens the same panel. */
export function DeskStatusMark({ status }: { status: DeskStatusView }) {
  const t = useT();
  return (
    <AppPopover
      label={t("status.label")}
      testID="desk-status-popover"
      anchor={({ ref, open, expanded }) => <IconAction ref={ref} testID="desk-status-mark" {...MARK[status.state]} label={`${t("status.label")}: ${status.words}`} expanded={expanded} onPress={open} />}
    >
      <StatusPanel panel={status.panel} />
    </AppPopover>
  );
}
