// The period of a project's or a coordinator's page (contracts/ui.md *Content* 1), in the top bar.
import type { Period } from "@micold/protocol";
import React from "react";
import { SelectField } from "../../../ui/SelectField";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";

const NAMES: Record<Period, MessageId> = { d7: "tokenUse.period.week", d30: "tokenUse.period.month", d90: "tokenUse.period.quarter", all: "tokenUse.period.all" };
const PERIODS = Object.keys(NAMES) as Period[];

/** The period of an address: 30 days unless it names another. */
export const periodOf = (value: string | undefined): Period => PERIODS.find((p) => p === value) ?? "d30";

export function PeriodField({ period, onPeriod, compact }: { period: Period; onPeriod(period: Period): void; compact?: boolean }) {
  const t = useT();
  return <SelectField testID="token-use-period" label={t("tokenUse.period")} compact={compact} value={period} onChange={onPeriod} options={PERIODS.map((value) => ({ value, label: t(NAMES[value]) }))} />;
}
