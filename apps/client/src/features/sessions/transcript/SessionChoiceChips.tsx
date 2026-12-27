// The composer's session choices (#2344, contracts/client-ui.md): the Model, Effort and Mode chips of a
// structured session. Each names the session row's choice and sends a pick; a refused change says so and
// why, and the chip keeps showing the row's value. Moved out of Composer.tsx unchanged, plus the Model chip.
import { formatModelId } from "./modelName";
import { DEFAULT_EFFORT, DEFAULT_MODEL, EFFORT_LEVELS, effortLabel, modelLabel } from "./sessionChoices";
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { modelValues, type DaemonId, type PermissionMode, type ReportedModel, type SessionId } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { AppText } from "../../../ui/AppText";
import { ChoiceChip } from "./ChoiceChip";
import { errorKeyOf } from "../../../platform/api/errors";
import { BypassConfirmDialog } from "../BypassConfirmDialog";
import { ModelNameDialog } from "../ModelNameDialog";
import { modeChoice, PERMISSION_MODES, ROW_DEFAULT_MODE } from "../permissionModes";

/** One chip's request to the orchestrator: busy while it runs, and the reason a refusal gave (cleared by the
 * next request or by `clear`). */
export function useChipRequest() {
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<MessageId | null>(null);
  const run = (request: () => Promise<void>) => {
    setBusy(true);
    setFailure(null);
    request().then(
      () => setBusy(false),
      (err: unknown) => {
        setBusy(false);
        setFailure(errorKeyOf(err));
      },
    );
  };
  return { busy, failure, run, clear: () => setFailure(null) };
}

/** A refused chip change: what was not changed, then why. */
export function ChipFailure({ title, failure }: { title: MessageId; failure: MessageId | null }) {
  const t = useT();
  if (!failure) return null;
  return (
    <View accessible accessibilityRole="alert">
      <AppText role="caption" tone="danger">{t(title)}</AppText>
      <AppText role="caption" tone="danger">{t(failure)}</AppText>
    </View>
  );
}

/** A structured session's reasoning effort (#2061 T057, FR-030) as a chip: the agent's default or one
 * of Claude Code's levels. The chip names the session row's choice; a refused change says so. */
export function EffortChip({ daemon, sessionId, effort, enabled }: { daemon: DaemonId; sessionId: SessionId; effort: string | undefined; enabled: boolean }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run, clear } = useChipRequest();
  const current = effort ?? DEFAULT_EFFORT;
  // A failure belongs to the effort it was shown for: a change from elsewhere drops it.
  useEffect(clear, [effort]);
  const choose = (value: string) => {
    if (busy) return;
    run(() => orchestrator.setEffort({ daemon, session: sessionId }, value === DEFAULT_EFFORT ? null : value));
  };
  // A level a later CLI reports, outside the known list, is shown by its own name.
  const known: readonly string[] = [DEFAULT_EFFORT, ...EFFORT_LEVELS];
  const values = known.includes(current) ? known : [...known, current];
  const label = (v: string) => effortLabel(t, v);
  return (
    <>
      <ChoiceChip testID="effort-chip" label={t("effort.current", { level: label(current) })} value={current} options={values.map((v) => ({ value: v, label: label(v) }))} onChange={choose} disabled={!enabled || busy} />
      <ChipFailure title="effort.failed" failure={failure} />
    </>
  );
}

/** A structured session's permission mode (#2206 FR-013) as a chip beside the effort chip: the mode it
 * is in, changed at any time; Bypass only after its confirmation. A refused change says so and the
 * chip keeps showing the session row's mode. While the Auto-unavailable notice shows, picking the mode
 * it already has is sent again: the daemon clears the notice on a mode request, not on a changed value. */
export function ModeChip({ daemon, sessionId, mode, autoUnavailable, enabled }: { daemon: DaemonId; sessionId: SessionId; mode: PermissionMode | undefined; autoUnavailable: boolean; enabled: boolean }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run, clear } = useChipRequest();
  const [confirming, setConfirming] = useState(false);
  const current = mode ?? ROW_DEFAULT_MODE;
  // A failure belongs to the mode it was shown for: a change from elsewhere drops it.
  useEffect(clear, [mode]);
  const send = (value: PermissionMode) => run(() => orchestrator.setPermissionMode({ daemon, session: sessionId }, value));
  const choose = (value: string) => {
    if (busy) return;
    const picked = PERMISSION_MODES.find((m) => m.value === value);
    if (!picked) return;
    if (picked.bypass) setConfirming(true);
    else send(picked.value);
  };
  return (
    <>
      <ChoiceChip
        testID="mode-chip"
        label={t("mode.current", { mode: t(modeChoice(current).label) })}
        value={current}
        options={PERMISSION_MODES.map((m) => ({ value: m.value, label: t(m.label) }))}
        onChange={choose}
        repick={autoUnavailable}
        disabled={!enabled || busy}
      />
      {confirming ? (
        <BypassConfirmDialog
          onConfirm={() => {
            setConfirming(false);
            send("bypass");
          }}
          onCancel={() => setConfirming(false)}
        />
      ) : null}
      <ChipFailure title="mode.failed" failure={failure} />
    </>
  );
}

/** The menu value of "Other model…"; no model name can equal it (it starts with `-`). */
const OTHER_MODEL = "-other";

/** A structured session's model (#2344 FR-003, #1737) as a chip: Default, the agent's reported models (else the
 * provider's shortcuts), the session's own name when it is none of them, and "Other model…" for a typed name.
 * The chip names the session row's choice, with the resolved model's version; a refused change says so, and a
 * change from elsewhere drops the failure. */
export function ModelChip({ daemon, sessionId, model, models, resolved, provider, enabled }: { daemon: DaemonId; sessionId: SessionId; model: string | undefined; models?: readonly ReportedModel[] | undefined; resolved?: string | undefined; provider?: string | undefined; enabled: boolean }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run, clear } = useChipRequest();
  const [typing, setTyping] = useState(false);
  const current = model ?? DEFAULT_MODEL;
  // A failure belongs to the model it was shown for: a change from elsewhere drops it.
  useEffect(clear, [model]);
  const send = (value: string) => run(() => orchestrator.setModel({ daemon, session: sessionId }, value === DEFAULT_MODEL ? null : value));
  const choose = (value: string) => {
    if (busy) return;
    if (value === OTHER_MODEL) setTyping(true);
    else send(value);
  };
  const reported = new Map((models ?? []).map((m) => [m.value, m]));
  const label = (v: string) => reported.get(v)?.displayName ?? modelLabel(t, v);
  const options = [...modelValues(models, provider, current).map((v) => ({ value: v, label: label(v) })), { value: OTHER_MODEL, label: t("model.other") }];
  return (
    <>
      <ChoiceChip testID="model-chip" label={t("model.current", { model: resolved ? formatModelId(resolved) : label(current) })} value={current} options={options} onChange={choose} disabled={!enabled || busy} />
      {typing ? (
        <ModelNameDialog
          onConfirm={(name) => {
            setTyping(false);
            send(name);
          }}
          onDismiss={() => setTyping(false)}
        />
      ) : null}
      <ChipFailure title="model.failed" failure={failure} />
    </>
  );
}
