// Picking a GitHub issue or a Jira ticket for a new worktree (#2061 M4c2, M4c3b): the rows the daemon
// read for the project. When it held every open row the search stays here; otherwise a search asks
// the service, after a short pause in typing.
import React, { useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { AppText } from "../../ui/AppText";
import { AppTextField } from "../../ui/AppTextField";
import { Choice } from "../../ui/Choice";
import type { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";

/** At most this many rows are listed; typing narrows them. */
export const SHOWN = 20;
/** How long typing pauses before a search goes to the service. */
export const SEARCH_PAUSE_MS = 400;

type Listing<R> = { kind: "loading" } | { kind: "failed"; reason: MessageId } | { kind: "ready"; rows: R[]; complete: boolean };

/** What differs between the issue and the ticket picker. */
export interface ListingSource<R> {
  /** The open rows, or the service's hits for `search`. */
  list(search?: string): Promise<{ rows: R[]; complete: boolean }>;
  /** The rows matching `query`, at most `SHOWN`. */
  match(rows: readonly R[], query: string): R[];
  /** The catalog key for a failed read. */
  errorKey(err: unknown): MessageId;
  keyOf(row: R): string;
  label(row: R): string;
  testID: string;
  messages: { search: MessageId; loading: MessageId; none: MessageId };
}

/**
 * Rendered inside the dialog's `Portal`, which sits above the app's providers: the dialog passes its
 * translator and the source in, as context does not reach here. `source` must be stable per project.
 */
export function ListingPicker<R>({
  t,
  source,
  picked,
  onPick,
  disabled,
}: {
  t: ReturnType<typeof useT>;
  source: ListingSource<R>;
  picked?: string;
  onPick(row: R): void;
  disabled: boolean;
}) {
  const [query, setQuery] = useState("");
  const [all, setAll] = useState<Listing<R>>({ kind: "loading" });
  const [hits, setHits] = useState<Listing<R> | null>(null);

  useEffect(() => {
    let current = true;
    setAll({ kind: "loading" });
    source.list().then(
      (l) => current && setAll({ kind: "ready", rows: l.rows, complete: l.complete }),
      (err: unknown) => current && setAll({ kind: "failed", reason: source.errorKey(err) }),
    );
    return () => {
      current = false;
    };
  }, [source]);

  // A search the service answers: only when the listing was cut short and there is text to search for.
  const remote = all.kind === "ready" && !all.complete && query.trim() !== "";
  useEffect(() => {
    setHits(null);
    if (!remote) return;
    let current = true;
    const timer = setTimeout(() => {
      setHits({ kind: "loading" });
      source.list(query).then(
        (l) => current && setHits({ kind: "ready", rows: l.rows, complete: false }),
        (err: unknown) => current && setHits({ kind: "failed", reason: source.errorKey(err) }),
      );
    }, SEARCH_PAUSE_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [source, query, remote]);

  const listing = remote ? (hits ?? { kind: "loading" }) : all;
  const shown = useMemo(() => (listing.kind === "ready" ? source.match(listing.rows, remote ? "" : query) : []), [listing, query, remote, source]);
  return (
    <>
      <AppTextField
        testID={source.testID}
        label={t(source.messages.search)}
        value={query}
        onChangeText={setQuery}
        disabled={disabled || all.kind === "failed"}
        autoCapitalize="none"
        autoCorrect={false}
      />
      <View accessibilityRole="radiogroup">
        {shown.map((r) => (
          <Choice key={source.keyOf(r)} checked={picked === source.keyOf(r)} disabled={disabled} onPress={() => onPick(r)} label={source.label(r)} />
        ))}
      </View>
      {listing.kind === "loading" ? (
        <AppText role="caption">{t(source.messages.loading)}</AppText>
      ) : listing.kind === "failed" ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(listing.reason)}
        </AppText>
      ) : shown.length === 0 ? (
        <AppText role="caption">{t(source.messages.none)}</AppText>
      ) : null}
    </>
  );
}
