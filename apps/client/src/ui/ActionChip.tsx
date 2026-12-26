// The kit's chip (#3030, R-CHIP-1): one short line on the container tone in a 40 px target. It may show less
// than its accessible name says ("Default" for "Model: Default"), which its tooltip shows in full.
import React, { forwardRef, useEffect } from "react";
import { Pressable, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import type { AppTheme } from "../theme/buildTheme";
import { shape, spacing } from "../theme/tokens.generated";
import { useFocusRing } from "../platform/focusRing";
import { AppIcon } from "./AppIcon";
import { Tooltip } from "./Tooltip";

export interface ActionChipProps {
  /** The accessible name and the tooltip. */
  label: string;
  /** What the chip shows; the label when absent. */
  text?: string;
  onPress(): void;
  /** A MaterialCommunityIcons name, before the text. */
  icon?: string;
  disabled?: boolean;
  /** For a chip that opens something: whether that is open. */
  expanded?: boolean;
  testID?: string;
}

/** The touch target's height, in px (R-DENS-1). */
const TARGET = 40;
const ICON_SIZE = 16;

export const ActionChip = forwardRef<React.ComponentRef<typeof View>, ActionChipProps>(function ActionChip({ label, text = label, onPress, icon, disabled = false, expanded, testID }, ref) {
  const { colors, extraColors } = useTheme<AppTheme>();
  const ring = useFocusRing(colors.primary);
  // A browser tells no blur of a control that went off while it had the focus.
  const { onBlur } = ring;
  useEffect(() => {
    if (disabled) onBlur();
  }, [disabled]);
  const ink = disabled ? colors.onSurfaceDisabled : colors.onSurface;
  return (
    <Tooltip title={label} fit>
      <Pressable
        ref={ref}
        testID={testID}
        accessibilityRole="button"
        accessibilityLabel={label}
        aria-expanded={expanded}
        disabled={disabled}
        onPress={onPress}
        onFocus={ring.onFocus}
        onBlur={ring.onBlur}
        style={[{ minHeight: TARGET, justifyContent: "center", borderRadius: shape.small }, ring.style]}
      >
        {(state) => (
          <View
            style={{
              flexDirection: "row",
              alignItems: "center",
              gap: spacing.xs,
              padding: spacing.sm,
              borderRadius: shape.small,
              backgroundColor: !disabled && (state.pressed || (state as { hovered?: boolean }).hovered) ? colors.surfaceVariant : extraColors.surfaceContainer,
            }}
          >
            {icon ? <AppIcon name={icon} size={ICON_SIZE} color={ink} /> : null}
            <Text variant="labelMedium" numberOfLines={1} selectable={false} style={{ color: ink, flexShrink: 1, minWidth: 0 }}>
              {text}
            </Text>
          </View>
        )}
      </Pressable>
    </Tooltip>
  );
});
