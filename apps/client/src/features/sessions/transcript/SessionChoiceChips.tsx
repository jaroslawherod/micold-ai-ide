// The composer's session choices (#2344, contracts/client-ui.md): the Model, Effort and Mode chips of a
// structured session. Each names the session row's choice and sends a pick; a refused change says so and
// why, and the chip keeps showing the row's value. Moved out of Composer.tsx unchanged, plus the Model chip.
import { formatModelId } from "./modelName";
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import { Text } from "react-native-paper";
import type { DaemonId, PermissionMode, ReportedModel, SessionId } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import { ChoiceChip } from "./ChoiceChip";
import { errorKeyOf } from "../../../platform/api/errors";
import { BypassConfirmDialog } from "../BypassConfirmDialog";
import { modeChoice, PERMISSION_MODES, ROW_DEFAULT_MODE } from "../permissionModes";

/** Claude Code's levels, least to most (micold_core::sessions::structured::effort::EFFORT_LEVELS). */
export const EFFORT_LEVELS = ["low", "medium", "high", "xhigh", "max"] as const;

const DEFAULT_EFFORT = "default";

const EFFORT_LABEL: Record<(typeof EFFORT_LEVELS)[number] | typeof DEFAULT_EFFORT, MessageId> = {
  default: "effort.default",
  low: "effort.low",
  medium: "effort.medium",
  high: "effort.high",
  xhigh: "effort.xhigh",
  max: "effort.max",
};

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
      <Text variant="bodySmall">{t(title)}</Text>
      <Text variant="bodySmall">{t(failure)}</Text>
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
  const label = (v: string) => (Object.hasOwn(EFFORT_LABEL, v) ? t(EFFORT_LABEL[v as keyof typeof EFFORT_LABEL]) : v);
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

/** The model shortcuts the app accepts, in the order offered (micold_core::sessions::structured::model::MODEL_SHORTCUTS). */
export const MODEL_SHORTCUTS = ["sonnet", "opus", "haiku"] as const;

const DEFAULT_MODEL = "default";

const MODEL_LABEL: Record<(typeof MODEL_SHORTCUTS)[number] | typeof DEFAULT_MODEL, MessageId> = {
  default: "model.default",
  sonnet: "model.sonnet",
  opus: "model.opus",
  haiku: "model.haiku",
};

/** A structured session's model (#2344 FR-003) as a chip: the CLI's default or one of the shortcuts, plus
 * the session's own name when it is none of them. The chip names the session row's choice; a refused
 * change says so, and a change from elsewhere drops the failure. */
export function ModelChip({ daemon, sessionId, model, models, resolved, enabled }: { daemon: DaemonId; sessionId: SessionId; model: string | undefined; models?: readonly ReportedModel[] | undefined; resolved?: string | undefined; enabled: boolean }) {
  const t = useT();
  const { orchestrator } = useApi();
  const { busy, failure, run, clear } = useChipRequest();
  const current = model ?? DEFAULT_MODEL;
  // A failure belongs to the model it was shown for: a change from elsewhere drops it.
  useEffect(clear, [model]);
  const choose = (value: string) => {
    if (busy) return;
    run(() => orchestrator.setModel({ daemon, session: sessionId }, value === DEFAULT_MODEL ? null : value));
  };
  // A name set elsewhere is shown by its own name.
  const known: readonly string[] = [DEFAULT_MODEL, ...MODEL_SHORTCUTS];
  // The agent's own list, when it reported one (#1737); else the shortcuts.
  const listed = models?.length ? models.map((m) => m.value) : known;
  const values = listed.includes(current) ? listed : [...listed, current];
  const named = new Map((models ?? []).map((m) => [m.value, m.displayName ?? m.value]));
  const label = (v: string) => named.get(v) ?? (Object.hasOwn(MODEL_LABEL, v) ? t(MODEL_LABEL[v as keyof typeof MODEL_LABEL]) : v);
  return (
    <>
      <ChoiceChip testID="model-chip" label={t("model.current", { model: resolved ? formatModelId(resolved) : label(current) })} value={current} options={values.map((v) => ({ value: v, label: label(v) }))} onChange={choose} disabled={!enabled || busy} />
      <ChipFailure title="model.failed" failure={failure} />
    </>
  );
}
