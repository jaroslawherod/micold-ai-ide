// The desk's one line for a user who may not change things (#2989 FR-017).
import React from "react";
import { AppText } from "../../../ui";
import { useT } from "../../../i18n/IntlProvider";
import { useMayChange } from "../../../platform/api/useMayChange";

export function ReadOnly({ text }: { text: "coordinator.page.readOnly" | "desk.empty.readOnly" }) {
  const t = useT();
  return useMayChange() ? null : (
    <AppText role="caption" tone="muted" testID="coordinator-read-only">
      {t(text)}
    </AppText>
  );
}
