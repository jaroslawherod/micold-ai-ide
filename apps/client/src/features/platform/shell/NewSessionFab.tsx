// New session as an MD3 FAB (2174 FR-038, contracts/client-ui.md NewSessionFab): `extended` ("New
// session" beside its icon) at the top of the navigation drawer, `icon` (icon-only) at the top of the
// rail, `floating` at the bottom end corner of the phone's list level, where the list keeps
// `FAB_RESERVE` free below its last row. Its tooltip names Alt+N (Option+N on macOS, FR-033);
// disabled, it says why instead (`disabledReason`).
import React from "react";
import { Pressable, View, type ViewStyle } from "react-native";
import { FAB, useTheme } from "react-native-paper";
import { withShortcut } from "../../../platform/shortcuts";
import { useFocusRing } from "../../../platform/focusRing";
import { shape, spacing } from "../../../theme/tokens.generated";
import { Tooltip } from "../../../ui/Tooltip";

export type NewSessionFabVariant = "extended" | "icon" | "floating";

export interface NewSessionFabProps {
  variant: NewSessionFabVariant;
  /** The accessible name, the extended label and the tooltip. */
  label: string;
  onPress(): void;
  /** Why it cannot be used now; disables it. */
  disabledReason?: string;
}

/** The FAB's size, in px (MD3 FAB: 56). */
const FAB_SIZE = 56;
/** The room a list keeps below its last row for the floating FAB, in px: the FAB and its margins. */
export const FAB_RESERVE = FAB_SIZE + 2 * spacing.lg;

export function NewSessionFab({ variant, label, onPress, disabledReason }: NewSessionFabProps) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const disabled = disabledReason !== undefined;
  const slot: ViewStyle =
    variant === "floating" ? { position: "absolute", bottom: spacing.lg, end: spacing.lg } : { alignSelf: variant === "extended" ? "flex-start" : "center" };
  const fab = (
    <FAB
      testID="new-session-fab"
      icon="plus"
      label={variant === "extended" ? label : undefined}
      accessibilityLabel={label}
      disabled={disabled}
      onPress={disabled ? undefined : onPress}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      // On the rail it sits among the flat tiles (R-ELEV-1, R-SHAPE-1).
      mode={variant === "icon" ? "flat" : "elevated"}
      style={variant === "icon" ? [{ borderRadius: shape.medium }, ring.style] : ring.style}
    />
  );
  return (
    <View testID="new-session-fab-slot" style={slot}>
      {disabled ? (
        // A disabled FAB takes no hover: a plain pressable around it does, for the tooltip.
        <Tooltip title={`${label} — ${disabledReason}`}>
          <Pressable accessible={false} focusable={false}>
            {fab}
          </Pressable>
        </Tooltip>
      ) : (
        <Tooltip title={withShortcut(label, "newSession")}>{fab}</Tooltip>
      )}
    </View>
  );
}
