// *Mark as done* (#3141, FR-024): the day the change was made, today at first and never a later one.
import React, { useState } from "react";
import { AppButton, AppDialog, AppText, AppTextField } from "../../../ui";
import { useT } from "../../../i18n/IntlProvider";

const DAY_MS = 86_400_000;

/** Days since 1970-01-01 UTC, as the orchestrator counts them; null for what is no day up to today. */
export function dayOf(text: string): number | null {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(text)) return null;
  const at = Date.parse(`${text}T00:00:00Z`);
  // `2026-02-30` parses as a day in March.
  if (Number.isNaN(at) || isoDay(at / DAY_MS) !== text) return null;
  return at / DAY_MS > Math.floor(Date.now() / DAY_MS) ? null : at / DAY_MS;
}

export const isoDay = (day: number) => new Date(day * DAY_MS).toISOString().slice(0, 10);

export function DoneDialog({ what, onDismiss, onDone }: { what: string; onDismiss(): void; onDone(day: number): void }) {
  const t = useT();
  const [text, setText] = useState(() => isoDay(Math.floor(Date.now() / DAY_MS)));
  const day = dayOf(text);
  return (
    <AppDialog
      visible
      onDismiss={onDismiss}
      title={t("tokenUse.suggest.doneTitle")}
      testID="token-use-done-dialog"
      actions={
        <>
          <AppButton label={t("common.cancel")} onPress={onDismiss} />
          <AppButton emphasis="primary" label={t("tokenUse.suggest.doneConfirm")} disabled={day === null} onPress={() => day !== null && onDone(day)} testID="token-use-done-confirm" />
        </>
      }
    >
      <AppText>{what}</AppText>
      <AppTextField label={t("tokenUse.suggest.doneDate")} value={text} onChangeText={setText} error={day === null ? t("tokenUse.suggest.doneDateInvalid") : undefined} autoCorrect={false} testID="token-use-done-date" />
    </AppDialog>
  );
}
