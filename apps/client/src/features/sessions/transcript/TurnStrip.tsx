// The turn in progress, between the queue and the composer (#3001 US1): Stop, "Stopping…" from the press
// and in every window, and after ten seconds without an end the two ways on. A reader gets the words alone.
import React, { useState } from "react";
import { View } from "react-native";
import { useTheme } from "react-native-paper";
import type { DaemonId, SessionId, SessionInputView } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { errorKeyOf } from "../../../platform/api/errors";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import type { AppTheme } from "../../../theme/buildTheme";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppButton, AppCard, AppText } from "../../../ui";
import { AppIcon } from "../../../ui/AppIcon";
import { WhenMayChange } from "../../../ui/WhenMayChange";

const ICON_SIZE = 20;

export interface TurnStripProps {
  daemon: DaemonId;
  sessionId: SessionId;
  input: SessionInputView | null;
  /** False while nothing can be asked: disconnected, or the transcript is not live. */
  enabled: boolean;
  /** Too little height is left for more than the notice and its buttons. */
  brief?: boolean;
  /** The session is a coordinator's: stopped, its supervisor would start another one in its place. */
  coordinator?: boolean;
  /** Gives the focus to the composer: the pressed button goes away. */
  focusComposer(): void;
}

export function TurnStrip({ input, ...rest }: TurnStripProps) {
  const turn = input?.turn;
  // One per turn: what was pressed for a turn, and its failure, end with it.
  return turn?.phase === "busy" ? <Turn key={turn.turn} turn={turn.turn} stop={turn.stop} {...rest} /> : null;
}

function Turn({ daemon, sessionId, turn, stop, enabled, brief = false, coordinator = false, focusComposer }: Omit<TurnStripProps, "input"> & { turn: number; stop: "none" | "asked" | "overdue" }) {
  const t = useT();
  const { extraColors } = useTheme<AppTheme>();
  const { orchestrator } = useApi();
  const [asked, setAsked] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const ref = { daemon, session: sessionId };
  const ask = (request: () => Promise<void>) => {
    setAsked(true);
    setBusy(true);
    setFailure(null);
    focusComposer();
    request().then(
      () => setBusy(false),
      (err: unknown) => {
        setBusy(false);
        setAsked(false);
        setFailure(errorKeyOf(err));
      },
    );
  };
  const stopTurn = () => ask(() => orchestrator.stopTurn(ref, turn));
  const disabled = !enabled || busy;
  return (
    <View testID="turn-strip" style={{ gap: spacing.sm }}>
      {failure ? <AppBanner tone="error" testID="turn-failure" text={`${t("turn.stopFailed")} ${t(failure)}`} /> : null}
      {stop === "overdue" ? (
        <AppCard testID="turn-overdue" status="warning" padding="sm" gap="sm">
          <View testID="turn-overdue-text" accessibilityLiveRegion="polite" style={{ flexDirection: "row", gap: spacing.sm }}>
            <AppIcon name="alert-outline" size={ICON_SIZE} color={extraColors.warning} />
            <View style={{ flex: 1, minWidth: 0 }}>
              <AppText>{t("turn.stopOverdue")}</AppText>
              {brief || coordinator ? null : (
                <WhenMayChange>
                  <AppText role="caption" tone="muted">
                    {t("turn.stopSessionHint")}
                  </AppText>
                </WhenMayChange>
              )}
            </View>
          </View>
          <WhenMayChange>
            <View style={{ flexDirection: "row", flexWrap: "wrap", justifyContent: "flex-end", gap: spacing.sm }}>
              {coordinator ? null : <AppButton testID="turn-stop-session" label={t("turn.stopSession")} disabled={disabled} onPress={() => ask(() => orchestrator.stopSession(ref))} />}
              <AppButton testID="turn-stop-again" emphasis="tonal" icon="stop-circle-outline" label={t("turn.stopAgain")} disabled={disabled} onPress={stopTurn} />
            </View>
          </WhenMayChange>
        </AppCard>
      ) : (
        <View style={{ flexDirection: "row", alignItems: "center", justifyContent: "flex-end", gap: spacing.sm }}>
          {asked || stop === "asked" ? (
            <View testID="turn-stopping" accessibilityLiveRegion="polite">
              <AppText role="caption" tone="muted">
                {t("turn.stopping")}
              </AppText>
            </View>
          ) : (
            <WhenMayChange>
              <AppButton testID="turn-stop" emphasis="tonal" icon="stop-circle-outline" label={t("turn.stop")} disabled={disabled} onPress={stopTurn} />
            </WhenMayChange>
          )}
        </View>
      )}
    </View>
  );
}
