// What the owner confirms before merges go without approval (#3247, FR-012, FR-014): the server's preview, as
// names. It is shown by whatever makes the change: a coordinator's settings, its project selection, a task.
import React from "react";
import { View } from "react-native";
import type { ApprovalConfirmation, ApprovalPreview } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { spacing } from "../../../theme/tokens.generated";
import { AppText } from "../../../ui/AppText";
import { ConfirmDialog } from "../../../ui/ConfirmDialog";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { projectLabel } from "../coordinatorCauseKey";

/** What a save sends to say that this preview was confirmed. */
export const confirmationOf = ({ projects, tasks }: ApprovalPreview): ApprovalConfirmation => ({ projects, tasks });

export interface ApprovalConfirmProps {
  preview: ApprovalPreview;
  /** The change adds `preview.projects` to a coordinator that already merges without approval. */
  added?: boolean;
  /** The lists are not the ones shown before: the save was answered `confirmation_outdated`. */
  outdated?: boolean;
  busy?: boolean;
  /** A translated refusal of the confirmed save. */
  failure?: string | null;
  onConfirm(): void;
  onDismiss(): void;
}

function Named({ title, names, testID }: { title: string; names: readonly string[]; testID: string }) {
  if (names.length === 0) return null;
  return (
    <View testID={testID}>
      <AppText role="bodyStrong">{title}</AppText>
      {names.map((name, i) => (
        <AppText key={i}>{name}</AppText>
      ))}
    </View>
  );
}

export function ApprovalConfirm({ preview, added = false, outdated = false, busy = false, failure = null, onConfirm, onDismiss }: ApprovalConfirmProps) {
  const t = useT();
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const tasks = useSnapshot((s) => s.snapshot?.tasks);
  const project = (identity: string) => projectLabel(identity, projects);
  // A lift of a "required" of linked tasks (FR-014) is asked in its own words, also when it reaches no task now.
  const lift = preview.lift === true;
  return (
    <ConfirmDialog
      testID="approval-confirm"
      title={t(lift ? "task.settings.lift.title" : "approvalConfirm.title")}
      body={t(lift ? "task.settings.lift.body" : added ? "approvalConfirm.addedBody" : "approvalConfirm.body")}
      notice={outdated ? t("approvalConfirm.outdated") : null}
      confirmLabel={t(lift ? "task.settings.lift.confirm" : added ? "approvalConfirm.addedConfirm" : "settings.project.approval.switchOff")}
      cancelLabel={t("common.cancel")}
      busy={busy}
      failure={failure}
      onConfirm={onConfirm}
      onDismiss={onDismiss}
    >
      <View style={{ gap: spacing.md }}>
        <Named testID="approval-confirm-projects" title={t(added ? "approvalConfirm.addedProjects" : "settings.orchestratorProjects.title")} names={preview.projects.map(project)} />
        <Named testID="approval-confirm-tasks" title={t(lift ? "task.settings.lift.tasks" : "approvalConfirm.tasks")} names={preview.tasks.map((id) => tasks?.find((x) => x.id === id)?.title ?? id)} />
        <Named testID="approval-confirm-no-checks" title={t("approvalConfirm.noChecksGreen")} names={preview.no_checks_green.map(project)} />
      </View>
    </ConfirmDialog>
  );
}
