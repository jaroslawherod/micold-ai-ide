// Creating a worktree (#2061 US2 scenario 2): on a new branch, on an existing one found by
// typeahead over the project's branches (a branch checked out elsewhere is listed but cannot be
// picked), or on a new branch named from a GitHub issue (M4c2). Creating can take minutes (setup scripts), so the dialog says so while it waits.
import React, { useEffect, useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { Button, Dialog, Portal, Text, TextInput } from "react-native-paper";
import type { BranchRow, LocationId, Project, WorktreeSource } from "@micold/protocol";
import { useApi } from "../../api/ApiProvider";
import { Choice } from "../../components/Choice";
import { useT } from "../../i18n/IntlProvider";
import { spacing } from "../../theme/tokens.generated";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";
import { issueBranch } from "./issueBranch";
import { IssuePicker } from "./IssuePicker";
import { useRequest } from "./useRequest";

/** At most this many branches are listed; typing narrows them. */
const SHOWN = 20;

const branchKey = (b: BranchRow) => (b.remote ? `${b.remote}/${b.name}` : b.name);

export function matchBranches(rows: BranchRow[], query: string): BranchRow[] {
  const q = query.trim().toLowerCase();
  return rows.filter((b) => branchKey(b).toLowerCase().includes(q)).slice(0, SHOWN);
}

export function NewWorktreeDialog({ project, onDismiss, onCreated }: { project: Project; onDismiss(): void; onCreated(location: LocationId): void }) {
  const t = useT();
  const { orchestrator } = useApi();
  const [source, setSource] = useState<"new" | "existing" | "issue">("new");
  const existing = source === "existing";
  const [name, setName] = useState("");
  const [issue, setIssue] = useState<number | undefined>(undefined);
  const [query, setQuery] = useState("");
  const [branches, setBranches] = useState<BranchRow[]>([]);
  const [listFailure, setListFailure] = useState<MessageId | null>(null);
  const [picked, setPicked] = useState<BranchRow | undefined>(undefined);
  const { busy, failure, run } = useRequest();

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
  const ready = existing ? chosen !== undefined : source === "issue" ? issue !== undefined && name.trim() !== "" : name.trim() !== "";
  const dismiss = () => {
    if (!busy) onDismiss();
  };
  const create = () => {
    if (busy || !ready) return;
    const [branch, from]: [string, WorktreeSource] = existing && chosen ? [chosen.name, chosen.remote ? { remote: chosen.remote } : "local"] : [name.trim(), "new"];
    run(() => orchestrator.createWorktree(project.daemonId, project.id, branch, from), onCreated);
  };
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
              <Choice
                checked={source === "issue"}
                onPress={() => {
                  setSource("issue");
                  setIssue(undefined);
                  setName("");
                }}
                label={t("worktree.new.fromIssue")}
              />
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
                <IssuePicker
                  t={t}
                  orchestrator={orchestrator}
                  project={project}
                  picked={issue}
                  disabled={busy}
                  onPick={(i) => {
                    setIssue(i.number);
                    setName(issueBranch(i));
                  }}
                />
                {issue !== undefined ? (
                  <>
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
                    />
                    <Text variant="bodySmall">{t("worktree.new.issueBranchHint")}</Text>
                  </>
                ) : null}
              </>
            ) : (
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
                autoFocus
              />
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
