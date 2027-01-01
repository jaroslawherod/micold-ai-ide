// Under a setting's value: where it comes from (global default, inherited, overridden here) and the way from
// an override to its default. Takes translated text, so that it can stand in a dialog's portal.
import React from "react";
import { View } from "react-native";
import { AppText } from "./AppText";
import { TextLink } from "./TextLink";

export interface OriginLink {
  label: string;
  href: string;
  onPress(): void;
  testID?: string;
}

export interface SettingOriginProps {
  /** Where the value comes from, one line each. */
  lines: readonly string[];
  links?: readonly OriginLink[];
  testID?: string;
}

export function SettingOrigin({ lines, links = [], testID }: SettingOriginProps) {
  return (
    <View>
      <View testID={testID}>
        {lines.map((line) => (
          <AppText key={line} role="caption" tone="muted">
            {line}
          </AppText>
        ))}
      </View>
      {links.map((link) => (
        <TextLink key={link.href + link.label} row {...link} />
      ))}
    </View>
  );
}
