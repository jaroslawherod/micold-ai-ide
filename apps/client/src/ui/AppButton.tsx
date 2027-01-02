// The kit's button (#2381 M3, R-BTN-1/2): four emphases, `shape.medium`, `labelLarge`. Built on Paper's
// TouchableRipple (state layers, focus ring) rather than its Button, which drops the selected state
// a chip needs. One primary per view and the destructive rules are documented in the rules doc.
import React from "react";
import { View } from "react-native";
import { ActivityIndicator, Text, TouchableRipple, useTheme } from "react-native-paper";
import { sansFamilyForWeight } from "../platform/fonts";
import { shape, spacing, state, typeScale } from "../theme/tokens.generated";
import { AppIcon } from "./AppIcon";
import { hoverFill, stateLayer } from "./AppListRow";

export type Emphasis = "primary" | "tonal" | "text" | "destructive";

export interface AppButtonProps {
  label: string;
  onPress(): void;
  emphasis?: Emphasis;
  icon?: string;
  /** For an icon that says something of its own, such as an unread mark. */
  iconTestID?: string;
  disabled?: boolean;
  loading?: boolean;
  /** The sidebar's slim button: a smaller target, same look. */
  compact?: boolean;
  /** Chip use: sets the selected accessibility state. */
  selected?: boolean;
  /** A button that opens and closes a part of the page: whether it is open. */
  expanded?: boolean;
  testID?: string;
  accessibilityLabel?: string;
  /** A label that may be long, such as a session's name: cut at the end of one line (R-TOOL-1). */
  oneLine?: boolean;
}

/** Touch target (R-DENS-1): 40 px, 30 px compact (the tree's rows). */
export const BUTTON_HEIGHT = 40;
export const BUTTON_HEIGHT_COMPACT = 30;
const ICON_SIZE = 20;

export function AppButton({ label, onPress, emphasis = "text", icon, iconTestID, disabled = false, loading = false, compact = false, selected, expanded, testID, accessibilityLabel, oneLine = false }: AppButtonProps) {
  const { colors } = useTheme();
  const inert = disabled || loading;
  const inks: Record<Emphasis, [string, string]> = {
    primary: [colors.primary, colors.onPrimary],
    tonal: [colors.secondaryContainer, colors.onSecondaryContainer],
    destructive: [colors.error, colors.onError],
    text: ["transparent", colors.primary],
  };
  const [fill, own] = inks[emphasis];
  const filled = emphasis !== "text";
  const chosen = selected && filled; // R-CHIP-1
  const ink = chosen ? colors.onPrimaryContainer : own;
  const rest = chosen ? colors.primaryContainer : fill;
  const height = compact ? BUTTON_HEIGHT_COMPACT : BUTTON_HEIGHT;
  return (
    <TouchableRipple
      onPress={inert ? undefined : onPress}
      disabled={inert}
      testID={testID}
      accessibilityRole="button"
      accessibilityLabel={accessibilityLabel ?? label}
      accessibilityState={{ disabled: inert, selected, expanded, busy: loading }}
      // react-native-web does not read `expanded` from the state.
      aria-expanded={expanded}
      rippleColor={ink}
      // A function: Paper's own hover fill is under any fill given here, so the button says its own.
      style={({ hovered }) => ({
        minHeight: height,
        borderRadius: shape.medium,
        justifyContent: "center",
        // A text button has no fill of its own: the ink's state layer lies over what is under it (#3454).
        backgroundColor: disabled ? (filled ? colors.surfaceDisabled : "transparent") : !hovered || inert ? rest : filled ? hoverFill(rest, ink) : stateLayer(ink, state.opacity.hover),
        borderWidth: selected && !filled ? 1 : 0,
        borderColor: colors.primary,
      })}
    >
      <View style={{ flexDirection: "row", alignItems: "center", justifyContent: "center", gap: spacing.xs, paddingHorizontal: compact ? spacing.xs : spacing.sm }}>
        {loading ? <ActivityIndicator size={16} color={ink} /> : icon ? <AppIcon testID={iconTestID} name={icon} size={ICON_SIZE} color={disabled ? colors.onSurfaceDisabled : ink} /> : null}
        <Text
          numberOfLines={oneLine ? 1 : undefined}
          style={{
            flexShrink: 1,
            color: disabled ? colors.onSurfaceDisabled : ink,
            fontFamily: sansFamilyForWeight(typeScale.labelLarge.weight),
            fontSize: typeScale.labelLarge.size,
            lineHeight: typeScale.labelLarge.lineHeight,
          }}
        >
          {label}
        </Text>
      </View>
    </TouchableRipple>
  );
}
