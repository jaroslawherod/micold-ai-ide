// Picking a GitHub issue for a new worktree (#2061 M4c2, US2 scenario 2): the project's open issues,
// read by the daemon with its own `gh` login. When the daemon held every open issue the search stays
// here; otherwise a search asks GitHub, after a short pause in typing.
import React, { useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { Text, TextInput } from "react-native-paper";
import type { IssueRow, OrchestratorApi, Project } from "@micold/protocol";
import { Choice } from "../../components/Choice";
import type { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { errorKeyOf } from "../session/errors";

/** At most this many issues are listed; typing narrows them. */
const SHOWN = 20;
/** How long typing pauses before a search goes to GitHub. */
export const SEARCH_PAUSE_MS = 400;

export function matchIssues(rows: readonly IssueRow[], query: string): IssueRow[] {
  const q = query.trim().toLowerCase();
  const number = q.replace(/^#/, "");
  return rows.filter((i) => !q || i.title.toLowerCase().includes(q) || (number !== "" && String(i.number).startsWith(number))).slice(0, SHOWN);
}

type Listing = { kind: "loading" } | { kind: "failed"; reason: MessageId } | { kind: "ready"; issues: IssueRow[]; complete: boolean };

/**
 * Rendered inside the dialog's `Portal`, which sits above the app's providers: the dialog passes its
 * translator and API in, as context does not reach here.
 */
export function IssuePicker({
  t,
  orchestrator,
  project,
  picked,
  onPick,
  disabled,
}: {
  t: ReturnType<typeof useT>;
  orchestrator: OrchestratorApi;
  project: Project;
  picked?: number;
  onPick(issue: IssueRow): void;
  disabled: boolean;
}) {
  const [query, setQuery] = useState("");
  const [all, setAll] = useState<Listing>({ kind: "loading" });
  const [hits, setHits] = useState<Listing | null>(null);

  useEffect(() => {
    let current = true;
    orchestrator.listIssues(project.daemonId, project.id).then(
      (l) => current && setAll({ kind: "ready", issues: l.issues, complete: l.complete }),
      (err: unknown) => current && setAll({ kind: "failed", reason: errorKeyOf(err) }),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, project]);

  // A search GitHub answers: only when the listing was cut short and there is text to search for.
  const remote = all.kind === "ready" && !all.complete && query.trim() !== "";
  useEffect(() => {
    setHits(null);
    if (!remote) return;
    let current = true;
    const timer = setTimeout(() => {
      setHits({ kind: "loading" });
      orchestrator.listIssues(project.daemonId, project.id, query).then(
        (l) => current && setHits({ kind: "ready", issues: l.issues, complete: false }),
        (err: unknown) => current && setHits({ kind: "failed", reason: errorKeyOf(err) }),
      );
    }, SEARCH_PAUSE_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [orchestrator, project, query, remote]);

  const listing = remote ? (hits ?? { kind: "loading" }) : all;
  const shown = useMemo(() => (listing.kind === "ready" ? matchIssues(listing.issues, remote ? "" : query) : []), [listing, query, remote]);
  return (
    <>
      <TextInput
        testID="worktree-issue-search"
        label={t("worktree.new.issueSearch")}
        accessibilityLabel={t("worktree.new.issueSearch")}
        value={query}
        onChangeText={setQuery}
        disabled={disabled || all.kind === "failed"}
        autoCapitalize="none"
        autoCorrect={false}
      />
      <View accessibilityRole="radiogroup">
        {shown.map((i) => (
          <Choice key={i.number} checked={picked === i.number} disabled={disabled} onPress={() => onPick(i)} label={t("worktree.new.issueOption", { number: i.number, title: i.title })} />
        ))}
      </View>
      {listing.kind === "loading" ? (
        <Text variant="bodySmall">{t("worktree.new.issuesLoading")}</Text>
      ) : listing.kind === "failed" ? (
        <Text accessibilityRole="alert" variant="bodySmall">
          {t(listing.reason)}
        </Text>
      ) : shown.length === 0 ? (
        <Text variant="bodySmall">{t("worktree.new.noIssue")}</Text>
      ) : null}
    </>
  );
}
