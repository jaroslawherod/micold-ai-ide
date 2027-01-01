// The kit's one chip (#2381 M5.4, R-CHIP-1): `shape.small`, `labelMedium`, `surfaceContainer` fill, one
// line. A choice and an action are buttons; with `onClose` it is an item with a button that removes it.
// Its tooltip says its whole name, of which it may show less (#3030: "Default" for "Model: Default").
// It has no translator: a chip also renders in a dialog's portal, outside the intl provider.
import React, { forwardRef, useEffect } from "react";
import { useWindowDimensions, View } from "react-native";
import { Text, TouchableRipple, useTheme } from "react-native-paper";
import { useFocusRing } from "../platform/focusRing";
import type { AppTheme } from "../theme/buildTheme";
import { isWide } from "../theme/layout";
import { shape, spacing } from "../theme/tokens.generated";
import { AppIcon } from "./AppIcon";
import { hoverFill } from "./AppListRow";
import { IconAction } from "./IconAction";
import { Tooltip } from "./Tooltip";

export interface AppChipProps {
  label: string;
  /** When the accessible name, which the tooltip shows, says more than the chip. */
  accessibilityLabel?: string;
  onPress?(): void;
  disabled?: boolean;
  /** For a chip that opens something: whether that is shown. */
  expanded?: boolean;
  /** `link` for a chip that goes elsewhere; `text` for one that only says something: it is no stop. */
  role?: "button" | "link" | "text";
  /** A MaterialCommunityIcons name, before the label. */
  icon?: string;
  /** For a chip that picks one of several: whether it is the chosen one (R-CHIP-1). */
  selected?: boolean;
  onClose?(): void;
  /** The close button's accessible name. */
  closeLabel?: string;
  testID?: string;
}

/** Touch target (R-DENS-1): 30 px, 40 px on a phone. */
const HEIGHT = 30;
const HEIGHT_NARROW = 40;
const ICON_SIZE = 16;

/** Hears the pointer for the tooltip and claims no press: a chip that is only text stays a part of
 * whatever it sits in (a Pressable here would take the press from the row around it). */
function Hover({ onHoverIn, onHoverOut, children }: { onHoverIn?: (e: unknown) => void; onHoverOut?: (e: unknown) => void; children: React.ReactNode }) {
  return (
    <View onPointerEnter={onHoverIn} onPointerLeave={onHoverOut}>
      {children}
    </View>
  );
}

export const AppChip = forwardRef<React.ComponentRef<typeof View>, AppChipProps>(function AppChip(
  { label, accessibilityLabel = label, onPress, disabled = false, expanded, selected, onClose, closeLabel = "", testID, role = "button", icon },
  ref,
) {
  const { colors, extraColors } = useTheme<AppTheme>();
  const ring = useFocusRing(colors.primary);
  // A browser tells no blur of a control that went off while it had the focus.
  const { onBlur } = ring;
  useEffect(() => {
    if (disabled) onBlur();
  }, [disabled]);
  const wide = isWide(useWindowDimensions().width);
  const height = wide ? HEIGHT : HEIGHT_NARROW;
  const ink = disabled ? colors.onSurfaceDisabled : expanded || selected ? colors.onPrimaryContainer : colors.onSurface;
  const box = {
    minHeight: height,
    maxWidth: "100%" as const,
    flexShrink: 1,
    justifyContent: "center" as const,
    borderRadius: shape.small,
    backgroundColor: expanded || selected ? colors.primaryContainer : extraColors.surfaceContainer,
  };
  const text = (
    <Text variant="labelMedium" numberOfLines={1} style={{ color: ink, flexShrink: 1 }}>
      {label}
    </Text>
  );
  const content = icon ? (
    <View style={{ flexDirection: "row", alignItems: "center", gap: spacing.xs }}>
      <AppIcon name={icon} size={ICON_SIZE} color={ink} />
      {text}
    </View>
  ) : (
    text
  );
  if (role === "text") {
    return (
      <Tooltip title={accessibilityLabel} fit>
        <Hover>
          <View ref={ref} testID={testID} accessibilityRole="text" accessibilityLabel={accessibilityLabel} style={[box, { paddingHorizontal: spacing.sm }]}>
            {content}
          </View>
        </Hover>
      </Tooltip>
    );
  }
  if (onClose) {
    return (
      <View ref={ref} testID={testID} style={[box, { flexDirection: "row", alignItems: "center", justifyContent: "flex-start", paddingStart: spacing.sm, gap: spacing.xs }]}>
        {text}
        <IconAction compact={wide} icon="close" label={closeLabel} onPress={onClose} disabled={disabled} />
      </View>
    );
  }
  return (
    <Tooltip title={accessibilityLabel} fit>
      <TouchableRipple
        ref={ref as never}
        testID={testID}
        onPress={disabled ? undefined : onPress}
        disabled={disabled}
        onFocus={ring.onFocus}
        onBlur={ring.onBlur}
        accessibilityRole={role}
        accessibilityLabel={accessibilityLabel}
        accessibilityState={{ disabled, expanded, ...(selected === undefined ? {} : { selected }) }}
        aria-expanded={expanded}
        aria-pressed={selected}
        rippleColor={ink}
        // 1 px off, not 2: a phone's 40 px chip and its ring then fit above the 48 px bar's line.
        // A function: Paper's own hover fill is under any fill given here, so the chip says its own.
        style={({ hovered }) => [box, hovered && !disabled ? { backgroundColor: hoverFill(box.backgroundColor, ink) } : null, { paddingHorizontal: spacing.sm }, ring.style, ring.style ? { outlineOffset: 1 } : null]}
      >
        {content}
      </TouchableRipple>
    </Tooltip>
  );
});
