// A menu of actions behind an icon button (2174 FR-036, contracts/client-ui.md OverflowMenu): an
// IconAction ("dots-vertical" by default) that opens a Paper Menu of `items`. The open menu registers
// in the overlay stack, so Escape closes it alone, even over a dialog; closing returns the keyboard to
// the button. Destructive items show in the error colour. An item with `choices` shows them in place of the
// items (#3030): a choice is two presses away.
import React, { useEffect, useState } from "react";
import type { View } from "react-native";
import { Menu, useTheme } from "react-native-paper";
import { useMenuOverlay } from "./useMenuOverlay";
import { IconAction } from "./IconAction";

/** What an item offers to choose from, shown in place of the menu's items (#3030). */
export interface OverflowMenuChoices {
  value: string;
  options: readonly { value: string; label: string }[];
  /** Called with a picked option other than the current one (any picked option when `repick`). */
  onChange(value: string): void;
  repick?: boolean;
}

export interface OverflowMenuItem {
  id: string;
  label: string;
  icon?: string;
  onPress(): void;
  destructive?: boolean;
  disabled?: boolean;
}

/** An item that opens its choices in the same place: `<id>-<value>` is a choice's test id. */
export interface OverflowMenuChoiceItem extends Omit<OverflowMenuItem, "onPress" | "destructive"> {
  choices: OverflowMenuChoices;
}

export interface OverflowMenuProps {
  /** The button's accessible name and tooltip. */
  label: string;
  items: readonly (OverflowMenuItem | OverflowMenuChoiceItem)[];
  /** The button's icon; "dots-vertical" unless the menu is the account's or the like. */
  icon?: string;
  /** False: the button is out of the tab order (see IconAction). */
  tabbable?: boolean;
  /** The button has no fill of its own (see IconAction). */
  plain?: boolean;
  /** The 32 px button (see IconAction), for a tree row. */
  compact?: boolean;
  testID?: string;
}

export function OverflowMenu({ label, items, icon = "dots-vertical", tabbable = true, plain = false, compact, testID }: OverflowMenuProps) {
  const theme = useTheme();
  // The ref is Paper's button container; on the web the focusable pressable is inside it.
  const { open, setOpen, anchorRef: button } = useMenuOverlay<React.ComponentRef<typeof View>>();
  const anchor = <IconAction ref={button} icon={icon} label={label} onPress={() => setOpen(true)} expanded={open} tabbable={tabbable} plain={plain} compact={compact} testID={testID} />;
  const [choosing, setChoosing] = useState<string | null>(null);
  // Escape closes the menu through the overlay stack: it opens on its items again.
  useEffect(() => {
    if (!open) setChoosing(null);
  }, [open]);
  // Mounted only while open, as ChoiceChip's: Paper's Menu shows and hides on animation frames.
  if (!open) return anchor;
  const close = () => setOpen(false);
  const chosen = items.find((item) => item.id === choosing);
  if (chosen && "choices" in chosen) {
    const { value, options, onChange, repick = false } = chosen.choices;
    return (
      // Its own key: Paper measures and places a menu once, when it appears.
      <Menu key={chosen.id} visible onDismiss={close} anchor={anchor} anchorPosition="bottom">
        {options.map((o) => (
          <Menu.Item
            key={o.value}
            testID={`${chosen.id}-${o.value}`}
            title={o.label}
            {...(o.value === value ? { trailingIcon: "check" } : {})}
            accessibilityState={{ selected: o.value === value }}
            onPress={() => {
              close();
              if (repick || o.value !== value) onChange(o.value);
            }}
          />
        ))}
      </Menu>
    );
  }
  return (
    <Menu key="items" visible onDismiss={close} anchor={anchor} anchorPosition="bottom">
      {items.map((item) => (
        <Menu.Item
          key={item.id}
          testID={item.id}
          title={item.label}
          leadingIcon={item.icon}
          disabled={item.disabled}
          titleStyle={"destructive" in item && item.destructive ? { color: theme.colors.error } : undefined}
          onPress={() => {
            if ("choices" in item) return setChoosing(item.id);
            close();
            item.onPress();
          }}
        />
      ))}
    </Menu>
  );
}
