// The permission modes of a structured Claude session (#2206 FR-012, FR-013): one list, in the order
// the New session dialog and the session view's chip show them, with the catalog keys of their names
// and one-line descriptions. Auto comes first because it is what a new session starts in (FR-005);
// Bypass is never a default (FR-010) and is the one choice that asks for a confirmation first.
import type { PermissionMode } from "@micold/protocol";
import type { MessageId } from "../../i18n/catalog";

export interface PermissionModeChoice {
  value: PermissionMode;
  label: MessageId;
  hint: MessageId;
  /** Choosing it needs the user's confirmation, which names its effect (942 FR-014). */
  bypass: boolean;
}

export const PERMISSION_MODES: readonly PermissionModeChoice[] = [
  { value: "auto", label: "mode.auto", hint: "mode.autoHint", bypass: false },
  { value: "default", label: "mode.default", hint: "mode.defaultHint", bypass: false },
  { value: "accept_edits", label: "mode.acceptEdits", hint: "mode.acceptEditsHint", bypass: false },
  { value: "plan", label: "mode.plan", hint: "mode.planHint", bypass: false },
  { value: "bypass", label: "mode.bypass", hint: "mode.bypassHint", bypass: true },
];

/** What a new structured session starts in when the user does not choose (FR-005, FR-010). */
export const DEFAULT_PERMISSION_MODE: PermissionMode = "auto";

/** A session row without a mode asks as Default: it was created before modes were reported. */
export const ROW_DEFAULT_MODE: PermissionMode = "default";

export function modeChoice(mode: PermissionMode): PermissionModeChoice {
  return PERMISSION_MODES.find((m) => m.value === mode) ?? PERMISSION_MODES[1]!;
}
