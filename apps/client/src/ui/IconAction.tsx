// An MD3 icon button (2174 FR-036, FR-039, contracts/client-ui.md IconAction): Paper's IconButton with
// a 48 px target, named by `label`, which its tooltip shows on hover, focus and long press, with the
// keys of its `shortcut` after it. Disabled,
// it is out of the tab order as any disabled button; hovering it still shows the tooltip, which then
// says why (`disabledReason`).
import React, { forwardRef, useEffect } from "react";
import { Pressable, type View } from "react-native";
import { IconButton, useTheme } from "react-native-paper";
import { withShortcut, type ShortcutId } from "../platform/shortcuts";
import { useFocusRing } from "../platform/focusRing";
import { Tooltip } from "./Tooltip";
import { useIsRtl } from "../platform/direction";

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
  /** A shortcut that does the same: the tooltip names its keys after the label (FR-032). */
  shortcut?: ShortcutId;
  /** False: out of the tab order (a tree row's button, reached with Shift+F10); still focusable by script. */
  tabbable?: boolean;
  /** A 32 px target with a 20 px icon, for a control that sits inside a field. */
  compact?: boolean;
  /** "danger": the icon in the error colour, for a state that needs a look. */
  tone?: "default" | "danger";
  /** A press also shows the tooltip and keeps it (Tooltip `press`): the label is what the button is for. */
  tipOnPress?: boolean;
  testID?: string;
}

/** The back arrow's icon; pass `mirrored` with it. */
export const BACK_ICON = "arrow-left";

/** The touch target, in px (MD3: 48 for a 24 px icon). */
export const ICON_TARGET = 48;

/** The compact touch target, in px (inside a field, #2340). */
export const COMPACT_TARGET = 32;
/** The least width of a touch target in a phone's bar (R-DENS-1). */
export const TOUCH_TARGET = 40;

export const IconAction = forwardRef<React.ComponentRef<typeof View>, IconActionProps>(function IconAction(
  { icon, label, onPress, disabled = false, disabledReason, selected, expanded, mirrored = false, shortcut, tabbable = true, compact = false, tone = "default", tipOnPress = false, testID },
  ref,
) {
  const theme = useTheme();
  const rtl = useIsRtl();
  const ring = useFocusRing(theme.colors.primary, true);
  // A browser tells no blur of a control that went off while it had the focus.
  const { onBlur } = ring;
  useEffect(() => {
    if (disabled) onBlur();
  }, [disabled]);
  // No translator here: an IconAction may render in a portal outside the IntlProvider (a menu in a dialog).
  const tip = disabled && disabledReason ? `${label} — ${disabledReason}` : withShortcut(label, shortcut);
  const target = compact ? COMPACT_TARGET : ICON_TARGET;
  const button = (
    <IconButton
      ref={ref as never}
      icon={mirrored ? { source: icon, direction: rtl ? "rtl" : "ltr" } : icon}
      size={compact ? 20 : 24}
      selected={selected}
      disabled={disabled}
      testID={testID}
      {...(tabbable ? {} : { focusable: false, tabIndex: -1 })}
      accessibilityLabel={label}
      aria-expanded={expanded}
      aria-selected={selected}
      iconColor={disabled ? theme.colors.onSurfaceDisabled : selected ? theme.colors.primary : tone === "danger" ? theme.colors.error : theme.colors.onSurfaceVariant}
      // Paper would fill it with `surface`, which shows as a tinted box on a card (#3047).
      containerColor="transparent"
      onPress={disabled ? undefined : onPress}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      style={[{ margin: 0, width: target, height: target }, ring.style]}
    />
  );
  if (!disabled) return <Tooltip title={tip} press={tipOnPress}>{button}</Tooltip>;
  // A disabled pressable takes no hover: a plain one around it does, for the tooltip. Its own key: a tip that showed
  // while the button was on goes with it (#3521).
  return (
    <Tooltip key="off" title={tip}>
      <Pressable accessible={false} focusable={false}>
        {button}
      </Pressable>
    </Tooltip>
  );
});
