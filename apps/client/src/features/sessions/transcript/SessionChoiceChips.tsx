// The composer's session choices (#2344, contracts/client-ui.md): the model, effort and mode of a structured
// session, as hooks (#3030): the composer calls each once and draws it as a chip or as an entry of its "+" menu,
// so a request, a refusal or a dialog outlives a change of form. Each names the session row's choice and sends a
// pick; a refused change says so and why, and the choice keeps showing the row's value.
import { formatModelId } from "./modelName";
import { DEFAULT_EFFORT, DEFAULT_MODEL, EFFORT_LEVELS, effortLabel, modelLabel } from "./sessionChoices";
import React, { useEffect, useState, type ReactNode } from "react";
import { modelValues, validateModelName, type DaemonId, type PermissionMode, type ReportedModel, type SessionId } from "@micold/protocol";
import { useApi } from "../../../platform/api/ApiProvider";
import { useT } from "../../../i18n/IntlProvider";
import type { MessageId } from "../../../i18n/catalog";
import type { ChoiceChipOption } from "./ChoiceChip";
import { errorKeyOf } from "../../../platform/api/errors";
import { BypassConfirmDialog } from "../BypassConfirmDialog";
import { MODEL_NAME_PROBLEM, ModelNameDialog } from "../ModelNameDialog";
import { modeChoice, PERMISSION_MODES, ROW_DEFAULT_MODE } from "../permissionModes";

/** What became of a value typed as a command's argument (#2333): taken, left for later while a request runs, or
 * refused with the reason. */
export type Typed = "done" | "busy" | { refused: MessageId; params?: Record<string, string> };

/** A session choice as the composer draws it. */
export interface SessionChoice {
  /** Names the choice and its value: "Model: Default". */
  label: string;
  /** The value alone: "Default". */
  text: string;
  value: string;
  options: readonly ChoiceChipOption[];
  onChange(value: string): void;
  repick: boolean;
  disabled: boolean;
  /** Why the last pick was not made. */
  refusal: { title: MessageId; failure: MessageId } | null;
  /** What a pick asks first: the Bypass confirmation, a model's name. */
  dialog: ReactNode;
}

/** A choice whose value can also be typed: `/effort <level>`, `/model <name>`. */
export interface TypedChoice extends SessionChoice {
  type(arg: string): Typed;
}

const refused = (title: MessageId, failure: MessageId | null) => (failure ? { title, failure } : null);

/** One choice's request to the orchestrator: busy while it runs, and the reason a refusal gave (cleared by the
 * next request or by `clear`). */
function useChipRequest() {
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

/** A structured session's reasoning effort (#2061 T057, FR-030): the agent's default or one of Claude Code's levels. */
export function useEffortChoice({ daemon, sessionId, effort, enabled }: { daemon: DaemonId; sessionId: SessionId; effort: string | undefined; enabled: boolean }): TypedChoice {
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
  return {
    label: t("effort.current", { level: label(current) }),
    text: label(current),
    value: current,
    options: values.map((v) => ({ value: v, label: label(v) })),
    onChange: choose,
    type: (arg) => {
      const level = arg.toLowerCase();
      if (!values.includes(level)) return { refused: "effort.invalid", params: { level: arg, levels: values.join(", ") } };
      if (busy) return "busy";
      if (level !== current) choose(level);
      return "done";
    },
    repick: false,
    disabled: !enabled || busy,
    refusal: refused("effort.failed", failure),
    dialog: null,
  };
}

/** A structured session's permission mode (#2206 FR-013): the mode it is in, changed at any
 * time; Bypass only after its confirmation. While the Auto-unavailable notice shows, picking the mode
 * it already has is sent again: the daemon clears the notice on a mode request, not on a changed value. */
export function useModeChoice({ daemon, sessionId, mode, autoUnavailable, enabled }: { daemon: DaemonId; sessionId: SessionId; mode: PermissionMode | undefined; autoUnavailable: boolean; enabled: boolean }): SessionChoice {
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
  const text = t(modeChoice(current).label);
  return {
    label: t("mode.current", { mode: text }),
    text,
    value: current,
    options: PERMISSION_MODES.map((m) => ({ value: m.value, label: t(m.label) })),
    onChange: choose,
    repick: autoUnavailable,
    disabled: !enabled || busy,
    refusal: refused("mode.failed", failure),
    dialog: confirming ? (
      <BypassConfirmDialog
        onConfirm={() => {
          setConfirming(false);
          send("bypass");
        }}
        onCancel={() => setConfirming(false)}
      />
    ) : null,
  };
}

/** The menu value of "Other model…"; no model name can equal it (it starts with `-`). */
const OTHER_MODEL = "-other";

/** A structured session's model (#2344 FR-003, #1737): Default, the agent's reported models (else the
 * provider's shortcuts), the session's own name when it is none of them, and "Other model…" for a typed name.
 * It is named with the resolved model's version; a change from elsewhere drops the failure. */
export interface ModelChoiceInput {
  daemon: DaemonId;
  sessionId: SessionId;
  model: string | undefined;
  models?: readonly ReportedModel[] | undefined;
  resolved?: string | undefined;
  provider?: string | undefined;
  enabled: boolean;
}

export function useModelChoice({ daemon, sessionId, model, models, resolved, provider, enabled }: ModelChoiceInput): TypedChoice {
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
  const text = resolved ? formatModelId(resolved) : label(current);
  return {
    label: t("model.current", { model: text }),
    text,
    value: current,
    options,
    onChange: choose,
    type: (name) => {
      const problem = validateModelName(name);
      if (problem) return { refused: MODEL_NAME_PROBLEM[problem] };
      if (busy) return "busy";
      if (name !== current) send(name);
      return "done";
    },
    repick: false,
    disabled: !enabled || busy,
    refusal: refused("model.failed", failure),
    dialog: typing ? (
      <ModelNameDialog
        onConfirm={(name) => {
          setTyping(false);
          send(name);
        }}
        onDismiss={() => setTyping(false)}
      />
    ) : null,
  };
}
