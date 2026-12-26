// An agent's destructive MCP tool (delete_worktree, delete_session, stop_session, …) waits for the
// user (#2284), and so does a coordinator's first write to a repository's issues (#2816): the oldest pending request shows here, on every page, naming the tool, the target and
// the requester, with Confirm and Deny. The orchestrator drops it from the list once any window
// answers or it expires, which closes the dialog.
import React, { useEffect, useState } from "react";
import type { PendingConfirmation } from "@micold/protocol";
import { AppButton } from "../../ui/AppButton";
import { AppDialog, AppDialogScroll } from "../../ui/AppDialog";
import { AppText } from "../../ui/AppText";
import { WhenMayChange } from "../../ui/WhenMayChange";
import { useApi } from "../../platform/api/ApiProvider";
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

/** Operations that delete or stop something: their Allow reads as destructive. */
const DESTRUCTIVE: ReadonlySet<PendingConfirmation["operation"]> = new Set(["delete_worktree", "delete_session", "stop_session"]);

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
      <AppText>{t(root ? "confirmation.adoptWorktreeRoot" : "confirmation.adoptWorktree", names)}</AppText>
      {targetDir !== undefined && targetDir !== target ? <AppText>{t("confirmation.worktreeFolder", { dir: targetDir })}</AppText> : null}
      {named && named.dirName !== named.name ? <AppText>{t("confirmation.parentFolder", { dir: named.dirName })}</AppText> : null}
      <AppText>{t(root ? "confirmation.adoptEffectRoot" : "confirmation.adoptEffect", names)}</AppText>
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
    <AppDialog
      visible
      size={current.issue ? "large" : "small"}
      onDismiss={() => answer(false)}
      busy={busy}
      title={t("confirmation.title")}
      testID="confirmation-dialog"
      actions={
        <>
          <AppButton label={t("confirmation.deny")} onPress={() => answer(false)} disabled={busy} />
          <AppButton label={t("confirmation.allow")} emphasis={DESTRUCTIVE.has(current.operation) ? "destructive" : "primary"} onPress={() => answer(true)} disabled={busy} />
        </>
      }
    >
      {current.operation === "adopt_worktree" ? (
        <AdoptionText item={current} t={t} />
      ) : (
        <AppText>
          {t(OPERATION_KEY[current.operation], {
            requester: current.requester,
            target: current.target,
            repository: current.issue?.repository ?? current.target,
            number: String(current.issue?.number ?? ""),
          })}
        </AppText>
      )}
      <AppText role="caption">{t("confirmation.tool", { tool: current.operation })}</AppText>
      {current.unsavedFiles !== undefined || current.unpushedCommits !== undefined ? (
        <AppText role="caption">{t("confirmation.loss", { files: current.unsavedFiles ?? 0, commits: current.unpushedCommits ?? 0 })}</AppText>
      ) : null}
      {current.retained ? (
        <>
          <AppText role="caption">{t("confirmation.retained")}</AppText>
          <AppText role="caption">{t("confirmation.expiresIn", { time: formatLeft((held[0]?.deadline ?? now) - Math.max(now, held[0]?.received ?? now)) })}</AppText>
        </>
      ) : null}
      {current.selfTargeted ? <AppText role="caption">{t("confirmation.self")}</AppText> : null}
      {current.issue ? <AppText role="caption">{t("confirmation.issueCovers", { repository: current.issue.repository })}</AppText> : null}
      {failed ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t("confirmation.failed")}
        </AppText>
      ) : null}
      {current.issue ? (
        // All of what is sent, as plain text: nothing in it is rendered or shortened (#2816).
        <AppDialogScroll tabStop maxHeight={320}>
          <AppText role="bodyStrong" selectable>
            {current.issue.title}
          </AppText>
          <AppText selectable testID="confirmation-issue-body">
            {current.issue.body || t("confirmation.issueNoText")}
          </AppText>
        </AppDialogScroll>
      ) : null}
    </AppDialog>
  );
}
