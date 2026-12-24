// An agent's destructive MCP tool (delete_worktree, delete_session, stop_session, …) waits for the
// user (#2284), and so does a coordinator's first write to a repository's issues (#2816): the oldest pending request shows here, on every page, naming the tool, the target and
// the requester, with Confirm and Deny. The orchestrator drops it from the list once any window
// answers or it expires, which closes the dialog.
import React, { useEffect, useState } from "react";
import { ScrollView } from "react-native";
import { Button, Dialog, Text } from "react-native-paper";
import type { PendingConfirmation } from "@micold/protocol";
import { AppDialog } from "../../components/AppDialog";
import { WhenMayChange } from "../../components/WhenMayChange";
import { useApi } from "../../api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import { useNow } from "../../platform/useNow";

/** Catalog keys are area.camelCase, so each operation maps to its own literal key. */
const OPERATION_KEY = {
  delete_worktree: "confirmation.deleteWorktree",
  delete_session: "confirmation.deleteSession",
  stop_session: "confirmation.stopSession",
  interrupt_session: "confirmation.interruptSession",
  send_input: "confirmation.sendInput",
  create_issue: "confirmation.createIssue",
  comment_on_issue: "confirmation.commentOnIssue",
} as const;

/** `m:ss` of the time left, never below zero. */
function formatLeft(ms: number): string {
  const total = Math.max(0, Math.ceil(ms / 1000));
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

/** A pending prompt with the wall-clock moment it expires, taken when the list arrived (#2349). */
interface Held {
  item: PendingConfirmation;
  deadline: number;
  /** When the list arrived: `useNow` may lag behind it by up to a tick. */
  received: number;
}

/** An agent's confirmation is answered by who may change (#1736 FR-004): a viewer is not asked. */
export function ConfirmationHost() {
  return (
    <WhenMayChange>
      <ConfirmationDialog />
    </WhenMayChange>
  );
}

/**
 * What an adoption does (BUG-2600). Agents can set display names, and two may be equal, so a
 * worktree's folder has its own line when it differs, and the project folder is never a name. The
 * dialog renders in a portal, outside the provider `useT` reads, so `t` is passed in.
 */
function AdoptionText({ item, t }: { item: PendingConfirmation; t: ReturnType<typeof useT> }) {
  const { requester, target, targetDir, parent } = item;
  const named = parent?.kind === "worktree" ? parent : undefined;
  const root = parent?.kind === "project_root";
  const names = { requester, target, parent: named?.name ?? "" };
  return (
    <>
      <Text variant="bodyMedium">{t(root ? "confirmation.adoptWorktreeRoot" : "confirmation.adoptWorktree", names)}</Text>
      {targetDir !== undefined && targetDir !== target ? <Text variant="bodyMedium">{t("confirmation.worktreeFolder", { dir: targetDir })}</Text> : null}
      {named && named.dirName !== named.name ? <Text variant="bodyMedium">{t("confirmation.parentFolder", { dir: named.dirName })}</Text> : null}
      <Text variant="bodyMedium">{t(root ? "confirmation.adoptEffectRoot" : "confirmation.adoptEffect", names)}</Text>
    </>
  );
}

function ConfirmationDialog() {
  const t = useT();
  const { orchestrator } = useApi();
  const [held, setHeld] = useState<Held[]>([]);
  // A deadline from the wall clock stays right when a background tab throttles its timers.
  const now = useNow(1000);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  useEffect(
    () =>
      orchestrator.onConfirmations((list) => {
        const received = Date.now();
        setHeld(list.map((item) => ({ item, deadline: received + item.expiresInMs, received })));
      }),
    [orchestrator],
  );
  const current = held[0]?.item;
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
        {current.operation === "adopt_worktree" ? (
          <AdoptionText item={current} t={t} />
        ) : (
          <Text variant="bodyMedium">
            {t(OPERATION_KEY[current.operation], {
              requester: current.requester,
              target: current.target,
              repository: current.issue?.repository ?? current.target,
              number: String(current.issue?.number ?? ""),
            })}
          </Text>
        )}
        <Text variant="bodySmall">{t("confirmation.tool", { tool: current.operation })}</Text>
        {current.unsavedFiles !== undefined || current.unpushedCommits !== undefined ? (
          <Text variant="bodySmall">{t("confirmation.loss", { files: current.unsavedFiles ?? 0, commits: current.unpushedCommits ?? 0 })}</Text>
        ) : null}
        {current.retained ? (
          <>
            <Text variant="bodySmall">{t("confirmation.retained")}</Text>
            <Text variant="bodySmall">{t("confirmation.expiresIn", { time: formatLeft((held[0]?.deadline ?? now) - Math.max(now, held[0]?.received ?? now)) })}</Text>
          </>
        ) : null}
        {current.selfTargeted ? <Text variant="bodySmall">{t("confirmation.self")}</Text> : null}
        {current.issue ? <Text variant="bodySmall">{t("confirmation.issueCovers", { repository: current.issue.repository })}</Text> : null}
        {failed ? (
          <Text accessibilityRole="alert" variant="bodySmall">
            {t("confirmation.failed")}
          </Text>
        ) : null}
      </Dialog.Content>
      {current.issue ? (
        // All of what is sent, as plain text: nothing in it is rendered or shortened (#2816).
        <Dialog.ScrollArea style={{ maxHeight: 320 }}>
          <ScrollView tabIndex={0}>
            <Text variant="titleSmall" selectable>
              {current.issue.title}
            </Text>
            <Text variant="bodyMedium" selectable testID="confirmation-issue-body">
              {current.issue.body || t("confirmation.issueNoText")}
            </Text>
          </ScrollView>
        </Dialog.ScrollArea>
      ) : null}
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
