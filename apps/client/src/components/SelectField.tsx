// A dropdown field (2310 contracts/client-ui.md SelectField): a labelled field showing the selected
// option, which opens a Paper Menu of the options, and the selected option's `hint` beneath it. The
// open menu registers in the overlay stack, so Escape closes it alone and a dialog under it stays open;
// closing returns the keyboard to the field.
import React, { useEffect, useRef, useState } from "react";
import { Pressable, View } from "react-native";
import { Menu, Text, useTheme } from "react-native-paper";
import { push, type OverlayEntry } from "../platform/dialogStack";
import { useFocusRing } from "../platform/focusRing";
import { spacing } from "../theme/tokens.generated";

export interface SelectOption<T extends string> {
  value: T;
  label: string;
  hint?: string;
}

export interface SelectFieldProps<T extends string> {
  value: T;
  options: readonly SelectOption<T>[];
  /** Called with a picked option, the current one included. */
  onChange(value: T): void;
  disabled?: boolean;
  /** The field's label and accessible name. */
  label: string;
  testID?: string;
}

export function SelectField<T extends string>({ value, options, onChange, disabled = false, label, testID }: SelectFieldProps<T>) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const [open, setOpen] = useState(false);
  const entry = useRef<OverlayEntry>({ onDismiss: () => setOpen(false) });
  useEffect(() => {
    if (!open) return;
    return push(entry.current);
  }, [open]);
  const field = useRef<React.ComponentRef<typeof View>>(null);
  const wasOpen = useRef(false);
  useEffect(() => {
    // Closed with the keyboard still on the menu (now gone): put it back on the field.
    if (wasOpen.current && !open) {
      const active = typeof document === "undefined" ? null : document.activeElement;
      if (!active || active === document.body) (field.current as unknown as { focus?: () => void } | null)?.focus?.();
    }
    wasOpen.current = open;
  }, [open]);
  const selected = options.find((o) => o.value === value);
  const anchor = (
    <Pressable
      ref={field}
      testID={testID}
      role="button"
      accessibilityLabel={`${label}: ${selected?.label ?? ""}`}
      aria-haspopup="listbox"
      aria-expanded={open}
      accessibilityState={{ expanded: open, disabled }}
      disabled={disabled}
      onPress={() => setOpen(true)}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      style={[
        {
          minHeight: 48,
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "space-between",
          gap: spacing.sm,
          paddingHorizontal: spacing.md,
          borderWidth: 1,
          borderRadius: 4,
          borderColor: theme.colors.outline,
          opacity: disabled ? 0.5 : 1,
        },
        ring.style,
      ]}
    >
      <View style={{ flex: 1, minWidth: 0 }}>
        <Text variant="labelSmall" style={{ color: theme.colors.onSurfaceVariant }}>
          {label}
        </Text>
        <Text variant="bodyLarge" numberOfLines={1}>
          {selected?.label}
        </Text>
      </View>
      <Text style={{ color: theme.colors.onSurfaceVariant }}>{open ? "▴" : "▾"}</Text>
    </Pressable>
  );
  return (
    <View>
      {/* Mounted only while open, as ChoiceChip's: Paper's Menu shows and hides on animation frames. */}
      {open ? (
        <Menu visible onDismiss={() => setOpen(false)} anchor={anchor} anchorPosition="bottom" style={{ alignSelf: "stretch" }}>
          {options.map((o) => (
            <Menu.Item
              key={o.value}
              testID={testID ? `${testID}-${o.value}` : undefined}
              title={o.label}
              trailingIcon={o.value === value ? "check" : undefined}
              onPress={() => {
                setOpen(false);
                onChange(o.value);
              }}
              accessibilityState={{ selected: o.value === value }}
            />
          ))}
        </Menu>
      ) : (
        anchor
      )}
      {selected?.hint ? (
        <Text variant="bodySmall" style={{ color: theme.colors.onSurfaceVariant, marginTop: spacing.xs }}>
          {selected.hint}
        </Text>
      ) : null}
    </View>
  );
}
