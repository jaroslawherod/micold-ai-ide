// A one-of-N choice as a single row of segments (2310 contracts/client-ui.md SegmentedChoice): a
// radiogroup whose selected segment is the tab stop; the arrow keys move the choice and the focus to
// the next enabled segment (mirrored under a right-to-left locale), Home and End to the ends.
import React, { useRef } from "react";
import { Pressable, View } from "react-native";
import { Text, useTheme } from "react-native-paper";
import { useFocusRing } from "../../platform/focusRing";
import { useIsRtl } from "../../platform/direction";
import { spacing } from "../../theme/tokens.generated";

export interface SegmentedOption<T extends string> {
  value: T;
  label: string;
}

export interface SegmentedChoiceProps<T extends string> {
  value: T;
  options: readonly SegmentedOption<T>[];
  onChange(value: T): void;
  /** The whole row is inert (a request is running). */
  disabled?: boolean;
  /** The group's accessible name. */
  label: string;
  testID?: string;
}

type KeyEvent = { nativeEvent: { key: string }; preventDefault?: () => void };
type Focusable = { focus?: () => void };

function Segment({ label, checked, tabbable, disabled, first, last, onPress, onKey, segmentRef }: {
  label: string;
  checked: boolean;
  tabbable: boolean;
  disabled: boolean;
  first: boolean;
  last: boolean;
  onPress(): void;
  onKey(e: KeyEvent): void;
  segmentRef(el: Focusable | null): void;
}) {
  const theme = useTheme();
  const ring = useFocusRing(theme.colors.primary);
  const radius = 20;
  return (
    <Pressable
      ref={segmentRef as React.Ref<never>}
      role="radio"
      accessibilityLabel={label}
      accessibilityState={{ checked, disabled }}
      // react-native-web drops `accessibilityState` here, so the browser (and its tests) saw no state (#2205).
      aria-checked={checked}
      disabled={disabled}
      tabIndex={tabbable ? 0 : -1}
      focusable
      onPress={onPress}
      onKeyDown={onKey}
      onFocus={ring.onFocus}
      onBlur={ring.onBlur}
      style={[
        {
          flex: 1,
          minHeight: 40,
          alignItems: "center",
          justifyContent: "center",
          paddingHorizontal: spacing.md,
          borderWidth: 1,
          borderColor: theme.colors.outline,
          backgroundColor: checked ? theme.colors.secondaryContainer : "transparent",
          borderStartStartRadius: first ? radius : 0,
          borderEndStartRadius: first ? radius : 0,
          borderStartEndRadius: last ? radius : 0,
          borderEndEndRadius: last ? radius : 0,
          marginStart: first ? 0 : -1,
          opacity: disabled ? 0.5 : 1,
        },
        ring.style,
      ]}
    >
      <Text variant="labelLarge" numberOfLines={1} style={{ color: checked ? theme.colors.onSecondaryContainer : theme.colors.onSurface }}>
        {checked ? "✓ " : ""}
        {label}
      </Text>
    </Pressable>
  );
}

export function SegmentedChoice<T extends string>({ value, options, onChange, disabled = false, label, testID }: SegmentedChoiceProps<T>) {
  const rtl = useIsRtl();
  const refs = useRef(new Map<T, Focusable>());
  // The selected segment is the tab stop; with none selected (an option gone), the first.
  const stop = options.some((o) => o.value === value) ? value : options[0]?.value;
  const move = (to: T) => {
    onChange(to);
    refs.current.get(to)?.focus?.();
  };
  const onKey = (e: KeyEvent) => {
    const { key } = e.nativeEvent;
    const at = Math.max(0, options.findIndex((o) => o.value === value));
    const forward = rtl ? "ArrowLeft" : "ArrowRight";
    const back = rtl ? "ArrowRight" : "ArrowLeft";
    let to: T | undefined;
    if (key === forward || key === "ArrowDown") to = options[Math.min(options.length - 1, at + 1)]?.value;
    else if (key === back || key === "ArrowUp") to = options[Math.max(0, at - 1)]?.value;
    else if (key === "Home") to = options[0]?.value;
    else if (key === "End") to = options.at(-1)?.value;
    else return;
    e.preventDefault?.();
    if (to !== undefined && !disabled) move(to);
  };
  return (
    <View testID={testID} role="radiogroup" accessibilityLabel={label} aria-label={label} style={{ flexDirection: "row" }}>
      {options.map((o, i) => (
        <Segment
          key={o.value}
          label={o.label}
          checked={o.value === value}
          tabbable={o.value === stop}
          disabled={disabled}
          first={i === 0}
          last={i === options.length - 1}
          onPress={() => onChange(o.value)}
          onKey={onKey}
          segmentRef={(el) => (el ? refs.current.set(o.value, el) : refs.current.delete(o.value))}
        />
      ))}
    </View>
  );
}
