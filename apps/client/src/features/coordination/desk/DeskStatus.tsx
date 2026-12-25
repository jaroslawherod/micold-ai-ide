// The desk's status (#3030 FR-008 to FR-010): the connection, the daemons online and each one's plan usage, at the
// foot of the coordinator list, or as one mark on the collapsed list's rail that says the same in words. The
// connection and the daemon count always show; the plan usage scrolls when it has little height.
import React, { useState } from "react";
import { ScrollView, useWindowDimensions, View } from "react-native";
import type { Daemon } from "@micold/protocol";
import { useT, useTranslator } from "../../../i18n/IntlProvider";
import { DESK_PLAN_MAX_HEIGHT, DESK_PLAN_MAX_SHARE } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { AppText, CutText, StateMark } from "../../../ui";
import { IconAction } from "../../../ui/IconAction";
import { planLabel, planReading, Titled, usePlanUsages } from "../../platform/navigation/PlanUsageStatus";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";

export interface DeskPlan {
  id: Daemon["id"];
  /** The daemon's name, only when several are online. */
  daemon?: string;
  text: string;
  /** Every window's line, for hover and screen readers. */
  all: string;
  warning: boolean;
}

export interface DeskStatusView {
  state: "connected" | "warning" | "disconnected";
  connection: string;
  /** "2 of 2 daemons", once there is a snapshot to count. */
  daemons?: string;
  plans: DeskPlan[];
  /** The whole status, one line per part. */
  words: string;
}

const NONE: Daemon[] = [];

/** The status of this moment. Not connected it is only that: the counts and readings would be old. */
export function useDeskStatus(): DeskStatusView {
  const t = useT();
  const { locale } = useTranslator();
  const connected = useSnapshot((s) => s.connection.kind === "connected");
  const all = useSnapshot((s) => s.snapshot?.daemons);
  const online = connected ? (all ?? NONE).filter((d) => d.status === "online") : NONE;
  const usages = usePlanUsages(online.map((d) => d.id));
  const plans = online.flatMap((d): DeskPlan[] => {
    const usage = usages.get(d.id);
    const reading = usage ? planReading(t, locale, usage) : null;
    if (!reading) return [];
    const { window, percent, after } = reading.headline;
    return [{ id: d.id, ...(online.length > 1 ? { daemon: d.name } : {}), text: [t("status.list.plan", { window, percent }), ...after].join(" · "), all: reading.all, warning: reading.warning }];
  });
  const connection = t(connected ? "status.connected" : "status.disconnected");
  const daemons = connected && all ? t("status.list.daemons", { online: online.length, total: all.length }) : undefined;
  return {
    state: !connected ? "disconnected" : plans.some((p) => p.warning) ? "warning" : "connected",
    connection,
    ...(daemons === undefined ? {} : { daemons }),
    plans,
    words: [[connection, daemons].filter((x) => x !== undefined).join(" · "), ...plans.map((p) => (p.daemon === undefined ? p.all : `${p.daemon}: ${p.all}`))].join("\n"),
  };
}

/** The status under "All sessions". */
export function DeskStatus({ status }: { status: DeskStatusView }) {
  const t = useT();
  const { height } = useWindowDimensions();
  const [area, setArea] = useState(0);
  const [content, setContent] = useState(0);
  return (
    <View testID="desk-status" role="group" accessibilityLabel={t("status.label")} style={{ gap: spacing.xs, paddingHorizontal: spacing.sm }}>
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", columnGap: spacing.sm }}>
        <StateMark glyph={status.state === "disconnected" ? "○" : "●"} tone={status.state === "disconnected" ? "error" : "success"} label={status.connection} textTestID="desk-status-connection" />
        {status.daemons ? (
          <AppText role="caption" tone="muted" testID="desk-status-daemons">
            {status.daemons}
          </AppText>
        ) : null}
      </View>
      {status.plans.length > 0 ? (
        <ScrollView
          testID="desk-status-plans"
          role="region"
          accessibilityLabel={t("status.plan.label")}
          {...(content > area ? { tabIndex: 0 } : {})}
          onLayout={(e) => setArea(Math.ceil(e.nativeEvent.layout.height))}
          onContentSizeChange={(_, all) => setContent(Math.floor(all))}
          style={{ flexGrow: 0, maxHeight: Math.min(DESK_PLAN_MAX_HEIGHT, Math.round(height * DESK_PLAN_MAX_SHARE)) }}
          contentContainerStyle={{ gap: spacing.xs }}
        >
          {status.plans.map((p) => (
            <Plan key={p.id} plan={p} />
          ))}
        </ScrollView>
      ) : null}
    </View>
  );
}

function Plan({ plan: p }: { plan: DeskPlan }) {
  const t = useT();
  const label = planLabel(t, p.all, p.daemon);
  return (
    <Titled title={label}>
      <View testID={`desk-status-plan-${p.id}`} role="group" accessibilityLabel={label}>
        {p.daemon === undefined ? null : (
          <CutText role="caption" tone="muted">
            {p.daemon}
          </CutText>
        )}
        <AppText role="caption" tone={p.warning ? "danger" : "muted"}>
          {p.text}
        </AppText>
      </View>
    </Titled>
  );
}

const MARK = {
  connected: { icon: "lan-connect", tone: "default" },
  warning: { icon: "alert-outline", tone: "danger" },
  disconnected: { icon: "lan-disconnect", tone: "danger" },
} as const;

/** The status on the rail: its tip says all of it, on hover, on focus and when pressed, also by touch. */
export function DeskStatusMark({ status }: { status: DeskStatusView }) {
  const t = useT();
  return <IconAction testID="desk-status-mark" {...MARK[status.state]} label={`${t("status.label")}: ${status.words}`} tipOnPress onPress={() => undefined} />;
}
