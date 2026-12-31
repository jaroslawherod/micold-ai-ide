// What "Default" of a coordinator's setting stands for over its projects (#3247), as shown.
import type { useT } from "../../../i18n/IntlProvider";

/** `null` where no project is selected; else the one value, or "per project" where they differ. */
export const standsForOf = (t: ReturnType<typeof useT>, values: readonly string[]): string | null => {
  const distinct = new Set(values);
  if (distinct.size === 0) return null;
  return distinct.size === 1 ? values[0]! : t("coordinatorSettings.perProject");
};

/** The "Default" choice or button: what it stands for in its name. */
export const defaultOf = (t: ReturnType<typeof useT>, standsFor: string | null): string => {
  if (standsFor === null) return t("coordinatorSettings.default.none");
  return standsFor === t("coordinatorSettings.perProject") ? t("coordinatorSettings.default.perProject") : t("coordinatorSettings.default", { value: standsFor });
};
