// An MD3 icon button (2174 FR-036, FR-039, contracts/client-ui.md IconAction): Paper's IconButton with
// a 48 px target, named by `label`, which its tooltip shows on hover, focus and long press. Disabled,
// it is out of the tab order as any disabled button; hovering it still shows the tooltip, which then
// says why (`disabledReason`).
import React, { forwardRef } from "react";
import { Pressable, type View } from "react-native";
import { IconButton, useTheme } from "react-native-paper";
import { useFocusRing } from "../platform/focusRing";
import { Tooltip } from "./Tooltip";

export interface IconActionProps {
  /** A MaterialCommunityIcons name. */
  icon: string;
  /** The accessible name, and the tooltip. */
  label: string;
  onPress(): void;
  disabled?: boolean;
  /** Why it is disabled: shown in the tooltip after the label. */
  disabledReason?: string;
  selected?: boolean;
  /** For a control that shows and hides something: whether that is shown. */
  expanded?: boolean;
  /** Mirrored under a right-to-left locale: a back arrow points the way back. */
  mirrored?: boolean;
  /** False: out of the tab order (a tree row's button, reached with Shift+F10); still focusable by script. */
  tabbable?: boolean;
  testID?: string;
}

/** The back arrow's icon; pass `mirrored` with it. */
export const BACK_ICON = "arrow-left";

/** The touch target, in px (MD3: 48 for a 24 px icon). */
export const ICON_TARGET = 48;

export const IconAction = forwardRef<React.ComponentRef<typeof View>, IconActionProps>(function IconAction(
  { icon, label, onPress, disabled = false, disabledReason, selected, expanded, mirrored = false, tabbable = true, testID },
  ref,
) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  // No translator here: an IconAction may render in a portal outside the IntlProvider (a menu in a dialog).
  const tip = disabled && disabledReason ? `${label} — ${disabledReason}` : label;
  const button = (
    <IconButton
      ref={ref as never}
      icon={mirrored ? { source: icon, direction: "auto" } : icon}
      size={24}
      selected={selected}
      disabled={disabled}
      testID={testID}
      {...(tabbable ? {} : { focusable: false, tabIndex: -1 })}
      accessibilityLabel={label}
      aria-expanded={expanded}
      aria-selected={selected}
      iconColor={disabled ? theme.colors.onSurfaceDisabled : selected ? theme.colors.primary : theme.colors.onSurfaceVariant}
      onPress={disabled ? undefined : onPress}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      style={[{ margin: 0, width: ICON_TARGET, height: ICON_TARGET }, ring.style]}
    />
  );
  if (!disabled) return <Tooltip title={label}>{button}</Tooltip>;
  // A disabled pressable takes no hover: a plain one around it does, for the tooltip.
  return (
    <Tooltip title={tip}>
      <Pressable accessible={false} focusable={false}>
        {button}
      </Pressable>
    </Tooltip>
  );
});
