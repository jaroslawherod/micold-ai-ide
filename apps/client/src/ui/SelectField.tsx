// A dropdown field (2310 contracts/client-ui.md SelectField): a labelled field showing the selected
// option, which opens an AppMenu of the options, and the selected option's `hint` beneath it. The
// open menu registers in the overlay stack, so Escape closes it alone and a dialog under it stays open;
// closing returns the keyboard to the field.
import React from "react";
import { Pressable, View } from "react-native";
import { useTheme } from "react-native-paper";
import { AppIcon } from "./AppIcon";
import { AppMenu } from "./AppMenu";
import { AppText } from "./AppText";
import { useMenuOverlay } from "./useMenuOverlay";
import { useFocusRing } from "../platform/focusRing";
import { shape, spacing } from "../theme/tokens.generated";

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
  /** Where room is short, as in a top bar: the value alone, the label only for a screen reader. */
  compact?: boolean;
  testID?: string;
}

export function SelectField<T extends string>({ value, options, onChange, disabled = false, label, compact = false, testID }: SelectFieldProps<T>) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const { open, setOpen, anchorRef: field } = useMenuOverlay<React.ComponentRef<typeof View>>(disabled);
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
          borderRadius: shape.small,
          borderColor: theme.colors.outline,
          opacity: disabled ? 0.5 : 1,
        },
        ring.style,
      ]}
    >
      <View style={compact ? undefined : { flex: 1, minWidth: 0 }}>
        {compact ? null : (
          <AppText role="caption" tone="muted">
            {label}
          </AppText>
        )}
        <AppText numberOfLines={1}>{selected?.label}</AppText>
      </View>
      <AppIcon name={open ? "chevron-up" : "chevron-down"} size={20} color={theme.colors.onSurfaceVariant} />
    </Pressable>
  );
  return (
    <View>
      {/* Mounted only while open, as ChoiceChip's: Paper's Menu shows and hides on animation frames. */}
      {open ? (
        <AppMenu
          onDismiss={() => setOpen(false)}
          anchor={anchor}
          items={options.map((o) => ({
            key: o.value,
            testID: testID ? `${testID}-${o.value}` : undefined,
            label: o.label,
            selected: o.value === value,
            checked: o.value === value,
            onPress: () => {
              setOpen(false);
              onChange(o.value);
            },
          }))}
        />
      ) : (
        anchor
      )}
      {selected?.hint ? (
        <View style={{ marginTop: spacing.xs }}>
          <AppText role="caption" tone="muted">
            {selected.hint}
          </AppText>
        </View>
      ) : null}
    </View>
  );
}
