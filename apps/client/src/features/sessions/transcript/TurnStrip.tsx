// The turn in progress (#3001 US1): Stop, and "Stopping…" from the press and in every window, are in the message
// box's row beside Send (#3030); after ten seconds without an end the two ways on, and a stop that failed, are in a
// notice above the box. A reader, who has no message box, gets the words alone there.
import React, { useState } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import type { DaemonId, SessionId, SessionInputView } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useMayChange } from "../../../platform/api/useMayChange";
import { errorKeyOf } from "../../../platform/api/errors";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import type { AppTheme } from "../../../theme/buildTheme";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppButton, AppCard, AppText } from "../../../ui";
import { AppIcon } from "../../../ui/AppIcon";
import { IconAction } from "../../../ui/IconAction";

const ICON_SIZE = 20;

export interface RunningTurn {
  stop: "none" | "asked" | "overdue";
  /** A stop is on its way: pressed here, or in another window. */
  stopping: boolean;
  /** Nothing can be asked: disconnected, the transcript is not live, or a request is under way. */
  disabled: boolean;
  failure: MessageId | null;
  stopTurn(): void;
  stopSession(): void;
}

/** What was pressed for a turn, and its failure: they end with it. */
interface Asked {
  turn: number;
  asked: boolean;
  busy: boolean;
  failure: MessageId | null;
}

/** `focusComposer` gives the focus to the composer: the pressed button goes away. */
export function useRunningTurn({ daemon, sessionId, input, enabled, focusComposer }: { daemon: DaemonId; sessionId: SessionId; input: SessionInputView | null; /** False while nothing can be asked: disconnected, or the transcript is not live. */ enabled: boolean; focusComposer(): void }): RunningTurn | null {
  const { orchestrator } = useApi();
  const [state, setState] = useState<Asked | null>(null);
  if (input?.turn.phase !== "busy") return null;
  const { turn, stop } = input.turn;
  const now = state?.turn === turn ? state : { turn, asked: false, busy: false, failure: null };
  const ref = { daemon, session: sessionId };
  const ask = (request: () => Promise<void>) => {
    setState({ turn, asked: true, busy: true, failure: null });
    focusComposer();
    const settle = (rest: Partial<Asked>) => setState((s) => (s?.turn === turn ? { ...s, busy: false, ...rest } : s));
    request().then(
      () => settle({}),
      (err: unknown) => settle({ asked: false, failure: errorKeyOf(err) }),
    );
  };
  return {
    stop,
    stopping: now.asked || stop === "asked",
    disabled: !enabled || now.busy,
    failure: now.failure,
    stopTurn: () => ask(() => orchestrator.stopTurn(ref, turn)),
    stopSession: () => ask(() => orchestrator.stopSession(ref)),
  };
}

export function Stopping() {
  const t = useT();
  return (
    <View testID="turn-stopping" accessibilityLiveRegion="polite">
      <AppText role="caption" tone="muted">
        {t("turn.stopping")}
      </AppText>
    </View>
  );
}

/** Stop, in the message box's row. `short` is its icon alone, `compact` that icon's smaller target: its "Stopping…" does
 * not fit there and is in the box's status line. An overdue stop has its buttons in the notice. */
export function TurnControl({ turn, short, compact }: { turn: RunningTurn; short: boolean; compact: boolean }) {
  const t = useT();
  if (turn.stop === "overdue") return null;
  if (turn.stopping) return short && compact ? <IconAction plain compact testID="turn-stop" icon="stop-circle-outline" label={t("turn.stopping")} disabled onPress={turn.stopTurn} /> : <Stopping />;
  const props = { testID: "turn-stop", icon: "stop-circle-outline", label: t("turn.stop"), disabled: turn.disabled, onPress: turn.stopTurn };
  return short ? <IconAction plain compact={compact} {...props} /> : <AppButton emphasis="tonal" {...props} />;
}

/** Whether the turn has anything to say above the message box. */
export const saysMore = (turn: RunningTurn, mayChange: boolean): boolean => turn.failure !== null || turn.stop === "overdue" || (!mayChange && turn.stopping);

/** What the turn says above the message box. `brief`: too little height is left for more than the notice and its
 * buttons. `coordinator`: the session is a coordinator's: stopped, its supervisor would start another one in its place. */
export function TurnNotice({ turn, brief, coordinator }: { turn: RunningTurn; brief: boolean; coordinator: boolean }) {
  const t = useT();
  const { extraColors } = useTheme<AppTheme>();
  const mayChange = useMayChange();
  return (
    <View testID="turn-strip" style={{ gap: spacing.sm }}>
      {turn.failure ? <AppBanner tone="error" testID="turn-failure" text={`${t("turn.stopFailed")} ${t(turn.failure)}`} /> : null}
      {turn.stop === "overdue" ? (
        <AppCard testID="turn-overdue" status="warning" padding="sm">
          {/* Brief, the words and the buttons share a line where they fit in one. */}
          <View style={brief ? { flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: spacing.sm } : { gap: spacing.sm }}>
            <View testID="turn-overdue-text" accessibilityLiveRegion="polite" style={{ flexDirection: "row", gap: spacing.sm, ...(brief ? { flexGrow: 1, flexShrink: 1 } : {}) }}>
              <AppIcon name="alert-outline" size={ICON_SIZE} color={extraColors.warning} />
              <View style={{ flexGrow: 1, flexShrink: 1, minWidth: 0 }}>
                <AppText>{t("turn.stopOverdue")}</AppText>
                {brief || coordinator || !mayChange ? null : (
                  <AppText role="caption" tone="muted">
                    {t("turn.stopSessionHint")}
                  </AppText>
                )}
              </View>
            </View>
            {mayChange ? (
              <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: spacing.sm, ...(brief ? { flexGrow: 1 } : {}) }}>
                {coordinator ? null : <AppButton testID="turn-stop-session" label={t("turn.stopSession")} disabled={turn.disabled} onPress={turn.stopSession} />}
                <AppButton testID="turn-stop-again" emphasis="tonal" icon="stop-circle-outline" label={t("turn.stopAgain")} disabled={turn.disabled} onPress={turn.stopTurn} />
              </View>
            ) : null}
          </View>
        </AppCard>
      ) : !mayChange && turn.stopping ? (
        <Stopping />
      ) : null}
    </View>
  );
}
