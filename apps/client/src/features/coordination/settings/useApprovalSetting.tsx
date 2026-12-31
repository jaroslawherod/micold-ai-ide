// The approval before a merge as one setting of a coordinator or a task (#3247): a choice is previewed,
// confirmed where the preview asks for it, and saved. Answers the control's props and the confirmation,
// which the caller places; both are kept apart so that the control can sit in a dialog's portal.
import React from "react";
import type { Approval, ApprovalConfirmation, ApprovalPreview } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { useKeptRequest } from "../../../platform/api/useKeptRequest";
import { useCallerRole, useChangingState } from "../../../platform/api/useMayChange";
import { useDraft } from "../../../platform/drafts";
import { ApprovalConfirm, confirmationOf } from "./ApprovalConfirm";

export type ApprovalChoice = Approval | "default";

export const APPROVAL_NAMES = { required: "coordinatorSettings.approval.required", not_required: "coordinatorSettings.approval.notRequired" } as const;

interface Asked {
  value: Approval | null;
  preview: ApprovalPreview;
  outdated: boolean;
}

export interface ApprovalSettingOptions {
  /** What keeps its requests apart from other settings'. */
  key: { scope: "coordinator-approval" | "task-approval"; id: string };
  /** The choice stored; null is "default". */
  stored: Approval | null;
  /** The words of the "default" choice. */
  fallback: string;
  /** Whether to say why the caller cannot change it. */
  showReason: boolean;
  preview(value: Approval | null): Promise<ApprovalPreview>;
  save(value: Approval | null, confirm?: ApprovalConfirmation): Promise<{ outcome: "saved" } | { outcome: "confirmation_outdated"; preview: ApprovalPreview }>;
}

export function useApprovalSetting({ key: { scope, id }, stored, fallback, showReason, preview, save: store }: ApprovalSettingOptions) {
  const t = useT();
  const isOwner = useCallerRole() === "owner";
  const check = useKeptRequest(`${scope}-check:${id}`);
  const save = useKeptRequest(`${scope}:${id}`);
  const [sent, setSent] = useDraft<ApprovalChoice | null>(`asked:${scope}:${id}`, null);
  const [asked, setAsked] = useChangingState<Asked | null>(null);

  const send = (value: Approval | null, confirmed?: ApprovalPreview) => {
    setSent(value ?? "default");
    save.run(
      () => store(value, confirmed && confirmationOf(confirmed)),
      (result) => setAsked(result.outcome === "saved" ? null : { value, preview: result.preview, outdated: true }),
    );
  };
  const choose = (choice: ApprovalChoice) => {
    const value = choice === "default" ? null : choice;
    if (check.busy || save.busy || value === stored) return;
    save.clear();
    check.run(
      () => preview(value),
      (reached) => (reached.needs_confirm ? setAsked({ value, preview: reached, outdated: false }) : send(value)),
    );
  };
  const failed = save.failure ?? check.failure;
  // While the dialog is open nothing is saved yet, so the control shows what is stored.
  const shown: ApprovalChoice = save.busy && !asked && sent ? sent : (stored ?? "default");
  return {
    control: {
      value: shown,
      options: [
        { value: "default" as const, label: fallback },
        { value: "required" as const, label: t(APPROVAL_NAMES.required) },
        { value: "not_required" as const, label: t(APPROVAL_NAMES.not_required) },
      ],
      onChange: choose,
      disabled: !isOwner || save.busy,
      ...(showReason ? { reason: t("refusal.coordinator.ownerOnly") } : {}),
      ...(check.busy ? { loading: t("coordinatorSettings.checking") } : {}),
      ...(failed && !asked ? { failure: t(save.failure ? "settings.saveFailed" : "coordinatorSettings.checkFailed", { reason: t(failed) }) } : {}),
    },
    confirm:
      asked && isOwner ? (
        <ApprovalConfirm
          preview={asked.preview}
          outdated={asked.outdated}
          busy={save.busy}
          failure={save.failure ? t("settings.saveFailed", { reason: t(save.failure) }) : null}
          onConfirm={() => send(asked.value, asked.preview)}
          onDismiss={() => {
            save.clear();
            setAsked(null);
          }}
        />
      ) : null,
  };
}
