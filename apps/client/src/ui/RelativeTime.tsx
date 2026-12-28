// A relative time (2174 FR-017, contracts/client-ui.md RelativeTime): "3 hours ago" in the locale,
// ageing while shown, focusable, with the full date and time in a tooltip on hover and focus.
import React from "react";
import { Pressable } from "react-native";
import { useTheme } from "react-native-paper";
import { useTranslator } from "../i18n/IntlProvider";
import { useFocusRing } from "../platform/focusRing";
import { useNow } from "../platform/useNow";
import { AppText, type TextTone } from "./AppText";
import { Tooltip } from "./Tooltip";

export interface RelativeTimeProps {
  /** Epoch milliseconds. */
  at: number;
  /** `muted` beside text that is quieter than its row (R-PRIN-3). */
  tone?: TextTone;
  testID?: string;
}

export function RelativeTime({ at, tone, testID }: RelativeTimeProps) {
  const { formatSince, formatDateTime } = useTranslator();
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const now = useNow();
  const relative = formatSince(at, Math.max(now, at));
  const full = formatDateTime(new Date(at));
  return (
    <Tooltip title={full}>
      <Pressable
        accessible
        focusable
        accessibilityRole="text"
        accessibilityLabel={`${relative} (${full})`}
        testID={testID}
        onFocus={ring.onFocus}
        onBlur={ring.onBlur}
        style={[{ alignSelf: "flex-start" }, ring.style]}
      >
        <AppText role="caption" tone={tone}>
          {relative}
        </AppText>
      </Pressable>
    </Tooltip>
  );
}
