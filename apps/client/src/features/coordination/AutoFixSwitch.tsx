// Whether a coordinator's workers fix failed checks and conflicts without asking (#3072 FR-003), in the top
// bar's details panel. Plain props: the panel's portal has no translator, API or snapshot.
import React from "react";
import { View } from "react-native";
import { spacing } from "../../theme/tokens.generated";
import { AppBanner, SwitchRow } from "../../ui";

export interface AutoFixSwitchProps {
  label: string;
  /** What it does. */
  hint: string;
  value: boolean;
  /** While it is saved, and for a viewer. */
  disabled: boolean;
  /** Why the last change was not saved. */
  failure?: string;
  onChange(value: boolean): void;
}

export function AutoFixSwitch({ label, hint, value, disabled, failure, onChange }: AutoFixSwitchProps) {
  return (
    <View style={{ gap: spacing.xs }}>
      {failure ? <AppBanner tone="error" testID="coordinator-auto-fix-failure" text={failure} /> : null}
      <SwitchRow label={label} caption={hint} value={value} disabled={disabled} onChange={onChange} testID="coordinator-auto-fix" />
    </View>
  );
}
