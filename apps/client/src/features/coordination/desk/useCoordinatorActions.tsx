// What a user who may change things does with a coordinator (#2989 FR-006): start it, edit its projects and models (#2811 FR-005),
// remove it after a confirmation that names the work a removal would lose (#2915 FR-020).
import React, { useState, type ReactNode } from "react";
import { View } from "react-native";
import type { CoordinatorView, WorkerLoss } from "@micold/protocol";
import { useT } from "../../../i18n/IntlProvider";
import { useApi } from "../../../platform/api/ApiProvider";
import { useChangingState, useMayChange } from "../../../platform/api/useMayChange";
import { useRequest } from "../../../platform/api/useRequest";
import { spacing } from "../../../theme/tokens.generated";
import { AppText } from "../../../ui";
import { ConfirmDialog } from "../../../ui/ConfirmDialog";
import type { OverflowMenuItem } from "../../../ui/OverflowMenu";
import { UnsavedWorkList } from "../../../ui/UnsavedWorkList";
import { useSnapshot } from "../../platform/sidebar/SnapshotProvider";
import { useOpenTokenUse } from "../../sessions/tokenUse/open";
import { composerState, projectLabel } from "../coordinatorCauseKey";
import { NewCoordinatorDialog } from "../NewCoordinatorDialog";

export interface CoordinatorActions {
  /** Start or Start again, where the state allows it and the user may. */
  start?: OverflowMenuItem;
  /** Every action of the menu; who may only read has Token use alone. */
  items: OverflowMenuItem[];
  /** Why the last start was refused, in words. */
  failure: string | null;
  dialogs: ReactNode;
}

export function useCoordinatorActions(c: CoordinatorView): CoordinatorActions {
  const t = useT();
  const { orchestrator } = useApi();
  const mayChange = useMayChange();
  const projects = useSnapshot((s) => s.snapshot?.projects);
  const { busy, failure, run, clear } = useRequest();
  const [dialog, setDialog] = useChangingState<"edit" | "remove" | null>(null);
  // The workers that a confirmed removal would take work from, and whether they changed since.
  const [loss, setLoss] = useState<{ workers: WorkerLoss[]; again: boolean } | null>(null);
  const composer = composerState(c.runtime);
  const open = (which: "edit" | "remove") => {
    clear();
    setLoss(null);
    setDialog(which);
  };
  const openTokenUse = useOpenTokenUse();
  // Every role may read it (#3141), so it stands before what only changes.
  const tokens: OverflowMenuItem = { id: "coordinator-token-use", label: t("tokenUse.menu.coordinator"), icon: "chart-box-outline", onPress: () => openTokenUse({ kind: "coordinator", id: c.id }) };
  const close = () => {
    clear();
    setDialog(null);
  };
  const starts = (id: string, label: string, request: () => Promise<unknown>): OverflowMenuItem => ({ id, label, icon: "play", disabled: busy, onPress: () => run(request, () => {}) });
  const start = !mayChange
    ? undefined
    : composer.start
      ? starts("coordinator-start", t("coordinator.action.start"), () => orchestrator.startCoordinatorSession(c.id))
      : composer.startAgain
        ? starts("coordinator-start-again", t("coordinator.action.startAgain"), () => orchestrator.startCoordinator(c.id))
        : undefined;
  return {
    start,
    items: mayChange
      ? [
          ...(start ? [start] : []),
          tokens,
          { id: "coordinator-edit", label: t("coordinator.action.editProjects"), icon: "pencil-outline", disabled: busy, onPress: () => open("edit") },
          { id: "coordinator-remove", label: t("coordinator.action.remove"), icon: "delete-outline", destructive: true, disabled: busy, onPress: () => open("remove") },
        ]
      : [tokens],
    failure: failure && dialog === null ? t(failure) : null,
    dialogs: (
      <>
        {dialog === "edit" ? <NewCoordinatorDialog editing={c} onDismiss={close} onDone={close} /> : null}
        {dialog === "remove" ? (
          <ConfirmDialog
            title={c.name}
            body={loss ? t("coordinator.worker.removeBody", { name: c.name, count: loss.workers.length }) : t("coordinator.remove.confirm", { name: c.name })}
            notice={loss?.again ? t("coordinator.worker.changed") : null}
            confirmLabel={t(loss ? "coordinator.worker.removeConfirm" : "coordinator.remove.yes")}
            destructive
            cancelLabel={t("coordinator.form.cancel")}
            busy={busy}
            failure={failure ? t(failure) : null}
            testID="coordinator-remove-dialog"
            onDismiss={close}
            onConfirm={() =>
              run(
                () => orchestrator.removeCoordinator(c.id, loss?.workers.map((w) => w.unit)),
                (answer) => (answer.outcome === "loss" ? setLoss({ workers: answer.workers, again: loss !== null }) : close()),
              )
            }
          >
            {loss?.workers.map((w) => (
              <View key={w.unit} testID={`remove-loss-${w.unit}`} style={{ gap: spacing.xs, paddingBottom: spacing.sm }}>
                <AppText role="bodyStrong">{t("coordinator.worker.place", { project: projectLabel(w.project, projects), branch: w.branch })}</AppText>
                {w.in_turn ? <AppText role="caption">{t("coordinator.worker.inTurn")}</AppText> : null}
                <UnsavedWorkList work={w.unsaved} testID={`remove-unsaved-${w.unit}`} />
              </View>
            ))}
          </ConfirmDialog>
        ) : null}
      </>
    ),
  };
}
