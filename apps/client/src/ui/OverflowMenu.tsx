// A menu of actions behind an icon button (2174 FR-036, contracts/client-ui.md OverflowMenu): an
// IconAction ("dots-vertical" by default) that opens an AppMenu of `items`. The open menu registers
// in the overlay stack, so Escape closes it alone, even over a dialog; closing returns the keyboard to
// the button. Destructive items show in the error colour. An item with `choices` shows them in place of the
// items (#3030): a choice is two presses away.
import React, { useEffect, useImperativeHandle, useRef, useState } from "react";
import type { View } from "react-native";
import { useMenuOverlay, type MenuHandle } from "./useMenuOverlay";
import { AppMenu } from "./AppMenu";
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
  /** Why it is disabled, shown under its label. */
  disabledReason?: string;
  /** A line above it sets it apart from the items before it. */
  divider?: boolean;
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
  /** The 32 px button (see IconAction), for a tree row. */
  compact?: boolean;
  /** Nothing in it can be done now: the button does not open it. */
  disabled?: boolean;
  testID?: string;
  menu?: React.Ref<MenuHandle>;
  /** Told when the menu opens, and when it closes or goes with its button. */
  onOpenChange?(open: boolean): void;
  /** Said under the items (AppMenu `note`); its test id is `<testID>-note`. */
  note?: string;
}

export function OverflowMenu({ label, items, icon = "dots-vertical", tabbable = true, compact, disabled = false, testID, menu, onOpenChange, note }: OverflowMenuProps) {
  // The ref is Paper's button container; on the web the focusable pressable is inside it.
  const { open, setOpen, anchorRef: button } = useMenuOverlay<React.ComponentRef<typeof View>>(disabled);
  const anchor = <IconAction ref={button} icon={icon} label={label} onPress={() => setOpen(true)} expanded={open} tabbable={tabbable} compact={compact} disabled={disabled} testID={testID} />;
  const [choosing, setChoosing] = useState<string | null>(null);
  useImperativeHandle(
    menu,
    () => ({
      open: (item?: string) => {
        setChoosing(item ?? null);
        setOpen(true);
      },
    }),
    [setOpen],
  );
  // Escape closes the menu through the overlay stack: it opens on its items again.
  useEffect(() => {
    if (!open) setChoosing(null);
  }, [open]);
  // Not only hidden: it would keep Escape, and come back by itself.
  useEffect(() => {
    if (disabled) setOpen(false);
  }, [disabled, setOpen]);
  const told = useRef(onOpenChange);
  told.current = onOpenChange;
  useEffect(() => {
    if (!open) return;
    told.current?.(true);
    return () => told.current?.(false);
  }, [open]);
  // Mounted only while open, as ChoiceChip's: Paper's Menu shows and hides on animation frames.
  if (!open || disabled) return anchor;
  const close = () => setOpen(false);
  const chosen = items.find((item) => item.id === choosing);
  if (chosen && "choices" in chosen) {
    const { value, options, onChange, repick = false } = chosen.choices;
    return (
      // Its own key: Paper measures and places a menu once, when it appears.
      <AppMenu
        key={chosen.id}
        onDismiss={close}
        anchor={anchor}
        items={options.map((o) => ({
          key: o.value,
          testID: `${chosen.id}-${o.value}`,
          label: o.label,
          selected: o.value === value,
          checked: o.value === value,
          onPress: () => {
            close();
            if (repick || o.value !== value) onChange(o.value);
          },
        }))}
      />
    );
  }
  return (
    <AppMenu
      key="items"
      onDismiss={close}
      anchor={anchor}
      note={note === undefined ? undefined : { text: note, testID: testID && `${testID}-note` }}
      items={items.map((item) => ({
        key: item.id,
        testID: item.id,
        label: item.label,
        icon: item.icon,
        disabled: item.disabled,
        disabledReason: item.disabledReason,
        divider: item.divider,
        destructive: "destructive" in item && item.destructive,
        onPress: () => {
          if ("choices" in item) return setChoosing(item.id);
          close();
          item.onPress();
        },
      }))}
    />
  );
}
