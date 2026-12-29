// The period of a project's or a coordinator's page (contracts/ui.md *Content* 1), in the top bar.
import type { Period } from "@micold/protocol";
import React from "react";
import { SelectField } from "../../../ui/SelectField";
import { useT } from "../../../i18n/IntlProvider";
import { wireMessage } from "./format";

export const PERIODS: readonly Period[] = ["d7", "d30", "d90", "all"];

/** The period of an address: 30 days unless it names another. */
export const periodOf = (value: string | undefined): Period => PERIODS.find((p) => p === value) ?? "d30";

export function PeriodField({ period, onPeriod }: { period: Period; onPeriod(period: Period): void }) {
  const t = useT();
  return <SelectField testID="token-use-period" label={t("tokenUse.period")} value={period} onChange={onPeriod} options={PERIODS.map((value) => ({ value, label: t(wireMessage("period", value)) }))} />;
}
