// The language control (FR-015, FR-019; 2174 FR-014, FR-015): one radio per available locale,
// operable with the keyboard, switching the locale at runtime without a reload. It sits in Settings ›
// Appearance only. Each language is named in its own language from a fixed table, never through the
// catalog, so neither the active locale nor the pseudo locale changes the names.
import React from "react";
import { useT } from "../../../i18n/IntlProvider";
import { useLocaleStore } from "../../../i18n/localeStore";
import { ChoiceGroup } from "../../../ui/ChoiceGroup";

/** Each locale's name in its own language (endonyms); not user-translatable text. */
export const LANGUAGE_NAMES: Readonly<Record<string, string>> = {
  en: "English",
  pl: "Polski",
  pseudo: "Pseudo (test)",
};

export function LocalePicker() {
  const t = useT();
  const locale = useLocaleStore((s) => s.locale);
  const available = useLocaleStore((s) => s.available);
  const setLocale = useLocaleStore((s) => s.setLocale);
  return (
    <ChoiceGroup
      label={t("locale.picker.label")}
      value={locale}
      options={available.map((code) => ({ value: code, label: LANGUAGE_NAMES[code] ?? code }))}
      onChange={setLocale}
      optionTestIDPrefix="locale-"
    />
  );
}
