// A run's status as a pill (2296 FR-004, FR-009): an icon and the word, never colour alone. Colours
// come from the kit's pill.
import React from "react";
import type { RunStatus } from "./runStatus";
import { useT } from "../../../i18n/IntlProvider";
import { AppPill, type PillTone } from "../../../ui";

const ICON: Record<RunStatus, string> = { running: "progress-clock", idle: "sleep", needsAnswer: "help-circle-outline", ended: "check-circle-outline", disconnected: "wifi-off" };
const TONE: Record<RunStatus, PillTone> = { running: "success", idle: "neutral", needsAnswer: "warning", ended: "neutral", disconnected: "error" };

export function StatusPill({ status }: { status: RunStatus }) {
  const t = useT();
  return <AppPill status testID="status-pill" iconTestID={`status-pill-icon-${ICON[status]}`} icon={ICON[status]} tone={TONE[status]} label={t(`runStatus.${status}`)} />;
}
