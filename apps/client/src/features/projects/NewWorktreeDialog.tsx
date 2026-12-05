// Creating a worktree (#2061 US2 scenario 2): on a new branch, on an existing one found by
// typeahead over the project's branches (a branch checked out elsewhere is listed but cannot be
// picked), or on a new branch named from a GitHub issue (M4c2) or a Jira ticket (M4c3b). Creating can take minutes (setup scripts), so the dialog says so while it waits.
import React, { useEffect, useMemo, useRef, useState } from "react";
import { ScrollView, View } from "react-native";
import { Button, Dialog, Portal, Text, TextInput } from "react-native-paper";
import type { BranchRow, IssueRow, LabelType, TicketRow, LocationId, Project, WorktreeSource } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { Choice } from "../../components/Choice";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";
import { DEFAULT_LABEL_TYPES, issueBranch, ticketBranch } from "./issueBranch";
import { issueSource } from "./IssuePicker";
import { ListingPicker } from "./ListingPicker";
import { ticketSource } from "./TicketPicker";
import { useRequest } from "./useRequest";

/** At most this many branches are listed; typing narrows them. */
const SHOWN = 20;

const branchKey = (b: BranchRow) => (b.remote ? `${b.remote}/${b.name}` : b.name);

export function matchBranches(rows: BranchRow[], query: string): BranchRow[] {
  const q = query.trim().toLowerCase();
  return rows.filter((b) => branchKey(b).toLowerCase().includes(q)).slice(0, SHOWN);
}

/** `issueTitle`: the title of the issue or ticket the worktree was made from, for its first prompt (#2061 M6c3). */
export function NewWorktreeDialog({ project, onDismiss, onCreated }: { project: Project; onDismiss(): void; onCreated(location: LocationId, issueTitle?: string): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const [source, setSource] = useState<"new" | "existing" | "issue" | "ticket">("new");
  const existing = source === "existing";
  const [name, setName] = useState("");
  // The picked issue number or ticket key; cleared whenever the source changes.
  const [issue, setIssue] = useState<string | undefined>(undefined);
  const issues = useMemo(() => issueSource(t, orchestrator, project), [t, orchestrator, project]);
  const tickets = useMemo(() => ticketSource(t, orchestrator, project), [t, orchestrator, project]);
  const [query, setQuery] = useState("");
  const [branches, setBranches] = useState<BranchRow[]>([]);
  const [listFailure, setListFailure] = useState<MessageId | null>(null);
  const [picked, setPicked] = useState<BranchRow | undefined>(undefined);
  const { busy, failure, run } = useRequest();
  // The daemon's own label mapping names an issue's branch type; its default stands until it is read.
  const [mapping, setMapping] = useState<readonly LabelType[]>(DEFAULT_LABEL_TYPES);
  // The picked row and the branch name derived from it: when the mapping arrives after the pick, the
  // name is derived again, unless the user has edited it meanwhile.
  const pickedRow = useRef<{ kind: "issue"; row: IssueRow } | { kind: "ticket"; row: TicketRow } | undefined>(undefined);
  const autoName = useRef("");
  const derive = (m: readonly LabelType[]) => (pickedRow.current?.kind === "issue" ? issueBranch(pickedRow.current.row, m) : pickedRow.current ? ticketBranch(pickedRow.current.row, m) : "");
  useEffect(() => {
    if (!pickedRow.current) return;
    const next = derive(mapping);
    const prev = autoName.current;
    setName((cur) => (cur === prev ? next : cur));
    autoName.current = next;
  }, [mapping]);
  useEffect(() => {
    let current = true;
    orchestrator.getLabelMapping(project.daemonId).then(
      (entries) => current && setMapping(entries),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [orchestrator, project.daemonId]);

  useEffect(() => {
    // Each switch to Existing branch lists again, so a failed list can be retried.
    setListFailure(null);
    setBranches([]);
    setPicked(undefined);
    if (!existing) return;
    let current = true;
    orchestrator.listBranches(project.daemonId, project.id).then(
      (rows) => current && setBranches(rows),
      (err: unknown) => current && setListFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, project, existing]);

  const shown = useMemo(() => matchBranches(branches, query), [branches, query]);
  // Only a branch the user can see is the one sent: typing it out of the list unpicks it, and a
  // branch past the shown cap is not sent either.
  const chosen = picked ? shown.find((b) => branchKey(b) === branchKey(picked) && !b.blocked) : undefined;
  const ready = existing ? chosen !== undefined : source === "issue" || source === "ticket" ? issue !== undefined && name.trim() !== "" : name.trim() !== "";
  const dismiss = () => {
    if (!busy) onDismiss();
  };
  const create = () => {
    if (busy || !ready) return;
    const [branch, from]: [string, WorktreeSource] = existing && chosen ? [chosen.name, chosen.remote ? { remote: chosen.remote } : "local"] : [name.trim(), "new"];
    // The picked issue's title, while the branch is still the one named from it: an edited name may
    // no longer refer to that issue.
    const issueTitle = (source === "issue" || source === "ticket") && name.trim() === autoName.current ? pickedRow.current?.row.title : undefined;
    run(
      () => orchestrator.createWorktree(project.daemonId, project.id, branch, from),
      (location) => onCreated(location, issueTitle),
    );
  };
  // The branch name field, typed for a new branch or prefilled from an issue.
  const branchName = (autoFocus: boolean) => (
    <TextInput
      testID="worktree-branch-name"
      label={t("worktree.new.branch")}
      accessibilityLabel={t("worktree.new.branch")}
      value={name}
      onChangeText={setName}
      onSubmitEditing={create}
      disabled={busy}
      autoCapitalize="none"
      autoCorrect={false}
      autoFocus={autoFocus}
    />
  );
  // Once an issue or a ticket is picked: its prefilled, editable branch name and a hint.
  const pickedBranch = (key: string | undefined, hint: MessageId) =>
    key !== undefined ? (
      <>
        {branchName(false)}
        <Text variant="bodySmall">{t(hint)}</Text>
      </>
    ) : null;
  return (
    <Portal>
      <Dialog visible onDismiss={dismiss} testID="new-worktree-dialog" style={{ width: "100%", maxWidth: 560, alignSelf: "center" }}>
        <Dialog.Title>{t("worktree.new.title", { project: project.name })}</Dialog.Title>
        <Dialog.ScrollArea>
          <ScrollView style={{ maxHeight: 420 }} contentContainerStyle={{ gap: spacing.sm, paddingVertical: spacing.sm }}>
            <Text variant="labelLarge">{t("worktree.new.source")}</Text>
            <View accessibilityRole="radiogroup">
              <Choice checked={source === "new"} onPress={() => setSource("new")} label={t("worktree.new.fromNew")} />
              <Choice checked={existing} onPress={() => setSource("existing")} label={t("worktree.new.fromExisting")} />
              {(["issue", "ticket"] as const).map((from) => (
                <Choice
                  key={from}
                  checked={source === from}
                  onPress={() => {
                    if (source === from) return;
                    setSource(from);
                    setIssue(undefined);
                    pickedRow.current = undefined;
                    setName("");
                  }}
                  label={t(from === "issue" ? "worktree.new.fromIssue" : "worktree.new.fromTicket")}
                />
              ))}
            </View>
            {existing ? (
              <>
                <TextInput
                  testID="worktree-branch-search"
                  label={t("worktree.new.search")}
                  accessibilityLabel={t("worktree.new.search")}
                  value={query}
                  onChangeText={(next) => {
                    setQuery(next);
                    if (picked && !matchBranches([picked], next).length) setPicked(undefined);
                  }}
                  disabled={busy}
                  autoCapitalize="none"
                  autoCorrect={false}
                />
                <View accessibilityRole="radiogroup">
                  {shown.map((b) => {
                    const label = b.remote ? t("worktree.new.remoteOption", { remote: b.remote, name: b.name }) : b.name;
                    return (
                      <Choice
                        key={branchKey(b)}
                        checked={chosen !== undefined && branchKey(chosen) === branchKey(b)}
                        disabled={b.blocked || busy}
                        onPress={() => setPicked(b)}
                        label={b.blocked ? t("worktree.new.blocked", { name: label }) : label}
                      />
                    );
                  })}
                </View>
                {listFailure ? (
                  <Text accessibilityRole="alert" variant="bodySmall">
                    {t(listFailure)}
                  </Text>
                ) : shown.length === 0 ? (
                  <Text variant="bodySmall">{t("worktree.new.noMatch")}</Text>
                ) : null}
              </>
            ) : source === "issue" ? (
              <>
                <ListingPicker
                  key="issue"
                  t={t}
                  source={issues}
                  picked={issue}
                  disabled={busy}
                  onPick={(i) => {
                    setIssue(String(i.number));
                    pickedRow.current = { kind: "issue", row: i };
                    autoName.current = issueBranch(i, mapping);
                    setName(autoName.current);
                  }}
                />
                {pickedBranch(issue, "worktree.new.issueBranchHint")}
              </>
            ) : source === "ticket" ? (
              <>
                <ListingPicker
                  key="ticket"
                  t={t}
                  source={tickets}
                  picked={issue}
                  disabled={busy}
                  onPick={(r) => {
                    setIssue(r.key);
                    pickedRow.current = { kind: "ticket", row: r };
                    autoName.current = ticketBranch(r, mapping);
                    setName(autoName.current);
                  }}
                />
                {pickedBranch(issue, "worktree.new.ticketBranchHint")}
              </>
            ) : (
              branchName(true)
            )}
            {busy ? <Text variant="bodySmall">{t("worktree.new.creating")}</Text> : null}
            {failure ? (
              <Text accessibilityRole="alert" variant="bodySmall">
                {t(failure)}
              </Text>
            ) : null}
          </ScrollView>
        </Dialog.ScrollArea>
        <Dialog.Actions>
          <Button testID="new-worktree-cancel" onPress={dismiss} disabled={busy} accessibilityLabel={t("common.cancel")}>
            {t("common.cancel")}
          </Button>
          <Button onPress={create} disabled={busy || !ready} accessibilityLabel={t("worktree.new.create")}>
            {t("worktree.new.create")}
          </Button>
        </Dialog.Actions>
      </Dialog>
    </Portal>
  );
}
