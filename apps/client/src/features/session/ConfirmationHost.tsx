// An agent's destructive MCP tool (delete_worktree, delete_session, stop_session, …) waits for the
// user (#2284): the oldest pending request shows here, on every page, naming the tool, the target and
// the requester, with Confirm and Deny. The orchestrator drops it from the list once any window
// answers or it expires, which closes the dialog.
import React, { useEffect, useState } from "react";
import { Button, Dialog, Text } from "react-native-paper";
import type { PendingConfirmation } from "@micold/protocol";
import { AppDialog } from "../../components/AppDialog";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";

/** Catalog keys are area.camelCase, so each operation maps to its own literal key. */
const OPERATION_KEY = {
  delete_worktree: "confirmation.deleteWorktree",
  delete_session: "confirmation.deleteSession",
  stop_session: "confirmation.stopSession",
  interrupt_session: "confirmation.interruptSession",
  send_input: "confirmation.sendInput",
} as const;

export function ConfirmationHost() {
  const t = useT();
  const { orchestrator } = useApi();
  const [items, setItems] = useState<PendingConfirmation[]>([]);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  useEffect(() => orchestrator.onConfirmations(setItems), [orchestrator]);
  const current = items[0];
  const key = current ? `${current.daemon}/${current.id}` : "";
  // A failure belongs to the prompt it was shown for.
  useEffect(() => setFailed(false), [key]);
  const answer = (allow: boolean) => {
    if (!current) return;
    setBusy(true);
    setFailed(false);
    orchestrator.answerConfirmation(current.daemon, current.id, allow).then(
      () => setBusy(false),
      () => {
        setBusy(false);
        setFailed(true);
      },
    );
  };
  if (!current) return null;
  return (
    <AppDialog visible onDismiss={() => answer(false)} busy={busy} testID="confirmation-dialog">
      <Dialog.Title>{t("confirmation.title")}</Dialog.Title>
      <Dialog.Content>
        <Text variant="bodyMedium">{t(OPERATION_KEY[current.operation], { requester: current.requester, target: current.target })}</Text>
        <Text variant="bodySmall">{t("confirmation.tool", { tool: current.operation })}</Text>
        {current.unsavedFiles !== undefined || current.unpushedCommits !== undefined ? (
          <Text variant="bodySmall">{t("confirmation.loss", { files: current.unsavedFiles ?? 0, commits: current.unpushedCommits ?? 0 })}</Text>
        ) : null}
        {current.selfTargeted ? <Text variant="bodySmall">{t("confirmation.self")}</Text> : null}
        {failed ? (
          <Text accessibilityRole="alert" variant="bodySmall">
            {t("confirmation.failed")}
          </Text>
        ) : null}
      </Dialog.Content>
      <Dialog.Actions>
        <Button onPress={() => answer(false)} disabled={busy} accessibilityLabel={t("confirmation.deny")}>
          {t("confirmation.deny")}
        </Button>
        <Button onPress={() => answer(true)} disabled={busy} accessibilityLabel={t("confirmation.allow")}>
          {t("confirmation.allow")}
        </Button>
      </Dialog.Actions>
    </AppDialog>
  );
}
