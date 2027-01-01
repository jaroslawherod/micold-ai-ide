// One setting of a coordinator or a task (#3247): its choices shown at once, where the value comes from, why
// it cannot be changed here, and what a check or a save of it came to. Takes translated text.
import React from "react";
import { View } from "react-native";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppLoading, AppText, SettingOrigin, type OriginLink } from "../../../ui";
import { ChoiceGroup, type ChoiceGroupOption } from "../../../ui/ChoiceGroup";

export interface SettingControlProps<T extends string> {
  /** The group's accessible name. */
  label: string;
  value: T;
  options: readonly ChoiceGroupOption<T>[];
  onChange(value: T): void;
  /** Where the value comes from, one line each. */
  source: readonly string[];
  /** The way from an override to its default. */
  links?: readonly OriginLink[];
  disabled?: boolean;
  /** Why it is disabled. */
  reason?: string;
  /** What is waited for before the change is made. */
  loading?: string;
  /** Why the last change was not made. */
  failure?: string;
  testID: string;
}

export function SettingControl<T extends string>({ label, value, options, onChange, source, links, disabled = false, reason, loading, failure, testID }: SettingControlProps<T>) {
  return (
    <View style={{ gap: spacing.xs }}>
      {failure ? <AppBanner tone="error" testID={`${testID}-failure`} text={failure} /> : null}
      <ChoiceGroup label={label} value={value} options={options} onChange={onChange} disabled={disabled || loading !== undefined} optionTestIDPrefix={`${testID}-`} />
      <SettingOrigin testID={`${testID}-source`} lines={source} {...(links ? { links } : {})} />
      {reason ? (
        <AppText role="caption" tone="muted" testID={`${testID}-reason`}>
          {reason}
        </AppText>
      ) : null}
      {loading ? <AppLoading label={loading} testID={`${testID}-checking`} /> : null}
    </View>
  );
}
