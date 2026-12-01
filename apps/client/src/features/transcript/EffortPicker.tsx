// A structured session's reasoning effort (#2061 T057, FR-030): the agent's default or one of Claude
// Code's levels. The feed's session row shows the current choice; a refused change says so.
import React, { useState } from "react";
import { View } from "react-native";
import { SegmentedButtons, Text } from "react-native-paper";
import type { DaemonId, SessionId } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../session/errors";

/** Claude Code's levels, least to most (micold_core::structured::effort::EFFORT_LEVELS). */
export const EFFORT_LEVELS = ["low", "medium", "high", "xhigh", "max"] as const;

const DEFAULT = "default";

const LABEL: Record<(typeof EFFORT_LEVELS)[number] | typeof DEFAULT, MessageId> = {
  default: "effort.default",
  low: "effort.low",
  medium: "effort.medium",
  high: "effort.high",
  xhigh: "effort.xhigh",
  max: "effort.max",
};

export interface EffortPickerProps {
  daemon: DaemonId;
  sessionId: SessionId;
  /** The session row's effort; absent is the default. */
  effort: string | undefined;
  enabled: boolean;
}

export function EffortPicker({ daemon, sessionId, effort, enabled }: EffortPickerProps) {
  const t = useT();
  const { orchestrator } = useApi();
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const current = effort ?? DEFAULT;

  const choose = (value: string) => {
    if (busy || value === current) return;
    setBusy(true);
    setFailure(null);
    orchestrator.setEffort({ daemon, session: sessionId }, value === DEFAULT ? null : value).then(
      () => setBusy(false),
      (err: unknown) => {
        setBusy(false);
        setFailure(errorKeyOf(err));
      },
    );
  };

  // A level a later CLI reports, outside the known list, is shown by its own name.
  const known: readonly string[] = [DEFAULT, ...EFFORT_LEVELS];
  const values = known.includes(current) ? known : [...known, current];
  const label = (v: string) => (Object.hasOwn(LABEL, v) ? t(LABEL[v as keyof typeof LABEL]) : v);
  return (
    <View testID="effort-picker" style={{ gap: spacing.xs }}>
      <Text testID="effort-current" variant="labelMedium" nativeID="effort-label">
        {t("effort.current", { level: label(current) })}
      </Text>
      <SegmentedButtons
        density="small"
        value={current}
        onValueChange={choose}
        buttons={values.map((v) => ({ value: v, label: label(v), testID: `effort-${v}`, accessibilityLabel: label(v), disabled: !enabled || busy }))}
      />
      {failure ? (
        <View accessible accessibilityRole="alert">
          <Text variant="bodySmall">{t("effort.failed")}</Text>
          <Text variant="bodySmall">{t(failure)}</Text>
        </View>
      ) : null}
    </View>
  );
}
