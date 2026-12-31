// One number of a coordinator or a task (#3247): a field that is empty while the value is the default, saved
// with Enter or its button, and "Default" that removes it. Takes `t`, since it also sits in a dialog's portal.
import React, { useEffect, useRef, useState } from "react";
import { View } from "react-native";
import type { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppBanner, AppButton, AppText, AppTextField } from "../../../ui";
import type { SavedValue } from "../useSavedValue";
import { defaultOf } from "./standsFor";

/** The narrowest a number's field gets beside its buttons, in px. */
export const FIELD_MIN = 200;

export interface NumberSettingProps {
  t: ReturnType<typeof useT>;
  label: string;
  min: number;
  max: number;
  /** The stored number as text, `""` for the default. */
  saved: SavedValue<string>;
  /** What "Default" stands for; `null` where nothing does. */
  standsFor: string | null;
  /** Where the value in force comes from, one line each. */
  source: readonly string[];
  disabled: boolean;
  testID: string;
}

export function NumberSetting({ t, label, min, max, saved, standsFor, source, disabled, testID }: NumberSettingProps) {
  const [text, setText] = useState(saved.shown);
  // A save here or in another window shows in the field.
  useEffect(() => setText(saved.shown), [saved.shown]);
  const field = useRef<{ focus(): void }>(null);
  const typed = text.trim();
  const valid = typed === "" || (/^\d+$/.test(typed) && Number(typed) >= min && Number(typed) <= max);
  const submit = () => {
    if (valid && !disabled) saved.change(typed === "" ? "" : String(Number(typed)));
  };
  // A button that was pressed gets disabled, so the keyboard goes back to the field.
  const press = (act: () => void) => () => {
    act();
    field.current?.focus();
  };
  const reset = defaultOf(t, standsFor);
  const idle = disabled || saved.busy;
  return (
    <View style={{ gap: spacing.xs }}>
      {saved.failure ? <AppBanner tone="error" testID={`${testID}-failure`} text={t("settings.saveFailed", { reason: t(saved.failure) })} /> : null}
      {/* Above the field, where it wraps: inside it a long label is cut on a narrow screen. */}
      <AppText>{label}</AppText>
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "flex-start", gap: spacing.sm }}>
        <View style={{ flexGrow: 1, minWidth: FIELD_MIN }}>
          <AppTextField
            dense
            label={label}
            placeholder={t("coordinatorSettings.default.none")}
            testID={testID}
            fieldRef={field}
            value={text}
            onChangeText={setText}
            onSubmitEditing={submit}
            keepFocusOnSubmit
            keyboardType="numeric"
            helper={t("coordinatorSettings.pace.range", { min, max })}
            error={valid ? undefined : t("settings.project.kanban.invalid", { min, max })}
            // Read-only, not disabled, while it saves: the keyboard stays in it.
            readOnly={idle}
          />
        </View>
        <AppButton label={t("settings.save")} accessibilityLabel={t("coordinatorSettings.pace.saveOf", { field: label })} emphasis="tonal" compact disabled={idle || !valid || typed === saved.shown} onPress={press(submit)} testID={`${testID}-save`} />
        <AppButton
          label={reset}
          accessibilityLabel={t("coordinatorSettings.pace.ofField", { action: reset, field: label })}
          compact
          disabled={idle || (saved.shown === "" && text === "")}
          onPress={press(() => (saved.shown === "" ? setText("") : saved.change("")))}
          testID={`${testID}-default`}
        />
      </View>
      <View testID={`${testID}-source`}>
        {source.map((line) => (
          <AppText key={line} role="caption" tone="muted">
            {line}
          </AppText>
        ))}
      </View>
    </View>
  );
}
