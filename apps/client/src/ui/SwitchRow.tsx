// A setting that is on or off (#3072): its words, a quieter line under them, and Paper's switch.
import React, { type Ref } from "react";
import { Pressable, View } from "react-native";
import { Switch } from "react-native-paper";
import { spacing } from "../theme/tokens.generated";
import { AppText } from "./AppText";
import { TOUCH_TARGET } from "./IconAction";

export interface SwitchRowProps {
  label: string;
  /** What the setting does, or where its value comes from. */
  caption: string;
  value: boolean;
  onChange(value: boolean): void;
  disabled?: boolean;
  /** Makes the label small where the row is a detail of what holds it, such as a card. */
  muted?: boolean;
  /** The switch's name, when the label alone does not say which; the caption is read after it. */
  accessibilityLabel?: string;
  /** The switch itself, for a caller that moves the focus there. */
  switchRef?: Ref<{ focus(): void }>;
  testID?: string;
}

export function SwitchRow({ label, caption, value, onChange, disabled = false, muted = false, accessibilityLabel = label, switchRef, testID }: SwitchRowProps) {
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.sm, minHeight: TOUCH_TARGET }}>
      {/* The switch is low (R-DENS-1), so its words flip it too. Not for the keyboard or a screen reader, which have it. */}
      <Pressable accessible={false} focusable={false} disabled={disabled} onPress={() => onChange(!value)} style={{ flex: 1, minHeight: TOUCH_TARGET, justifyContent: "center" }}>
        <AppText {...(muted ? { role: "caption" as const } : {})}>{label}</AppText>
        <AppText role="caption" tone="muted">
          {caption}
        </AppText>
      </Pressable>
      <Switch
        value={value}
        disabled={disabled}
        onValueChange={onChange}
        // react-native-web gives the input a name and nothing else, so the caption is part of it.
        accessibilityLabel={`${accessibilityLabel}. ${caption}`}
        testID={testID}
        {...({ ref: switchRef } as object)}
      />
    </View>
  );
}
