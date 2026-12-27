// The composer's Send control (#2296 FR-005): a round send arrow, and a small chevron beside it that opens
// the send options only when there is more than one (today there is one, so the chevron is hidden).
import React from "react";
import { View } from "react-native";
import { IconButton, useTheme } from "react-native-paper";
import { OverflowMenu } from "../../../ui/OverflowMenu";

export interface SendOption {
  id: string;
  label: string;
}

export interface SplitSendButtonProps {
  /** The send options; the first is what the arrow does. */
  options: readonly SendOption[];
  onSend(id: string): void;
  /** The arrow's accessible name. */
  label: string;
  /** The chevron's accessible name. */
  optionsLabel: string;
  busy?: boolean;
  disabled?: boolean;
  testID?: string;
}

export function SplitSendButton({ options, onSend, label, optionsLabel, busy = false, disabled = false, testID = "composer-send" }: SplitSendButtonProps) {
  const theme = useTheme();
  const first = options[0];
  const off = disabled || busy || !first;
  return (
    <View style={{ flexDirection: "row", alignItems: "center" }}>
      <IconButton
        testID={testID}
        mode="contained"
        icon="arrow-up"
        size={24}
        accessibilityLabel={label}
        accessibilityState={{ disabled: off, busy }}
        disabled={off}
        containerColor={off ? theme.colors.surfaceDisabled : theme.colors.primary}
        iconColor={off ? theme.colors.onSurfaceDisabled : theme.colors.onPrimary}
        onPress={() => first && onSend(first.id)}
        style={{ margin: 0 }}
      />
      {options.length > 1 ? (
        <OverflowMenu
          testID={`${testID}-options`}
          label={optionsLabel}
          icon="chevron-down"
          items={options.map((o) => ({ id: `${testID}-${o.id}`, label: o.label, disabled: off, onPress: () => onSend(o.id) }))}
        />
      ) : null}
    </View>
  );
}
