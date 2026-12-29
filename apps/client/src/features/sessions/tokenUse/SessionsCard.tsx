// A task's sessions (contracts/ui.md *Content* 9): name, started, total and the parts, sortable by a
// button in a column's head (R-CHIP-1) or, where the rows stack, by *Sort by*; a row opens its page.
import type { TokenSubject, UseRow } from "@micold/protocol";
import React from "react";
import { AppTable, AppText, useTableStacked, type AppTableColumn } from "../../../ui";
import { SelectField } from "../../../ui/SelectField";
import { TextLink, type TextLinkProps } from "../../../ui/TextLink";
import { useTranslator } from "../../../i18n/IntlProvider";
import { useLayout } from "../../../theme/layout";
import { Figure } from "./Figure";
import { Nothing, Section } from "./Section";
import { partName } from "./format";

const partTotal = (row: UseRow, part: string) => row.parts.filter((p) => p.part === part).reduce((n, p) => n + p.figures.total, 0);

const sortValue = (row: UseRow, sort: string) => (sort === "started" ? row.started : sort === "total" ? row.figures.total : partTotal(row, sort));

/** Stacked, the name is the row's way in and takes its whole width. */
function SessionLink(props: TextLinkProps) {
  return <TextLink {...props} row={useTableStacked()} />;
}

export interface SessionsCardProps {
  rows: readonly UseRow[];
  /** `total`, `started` or a part. */
  sort: string;
  onSort(sort: string): void;
  onOpen(subject: TokenSubject): void;
}

export function SessionsCard({ rows, sort, onSort, onOpen }: SessionsCardProps) {
  const { t, formatDateTime } = useTranslator();
  const { wide } = useLayout();
  const parts = [...new Set(rows.flatMap((r) => r.parts.map((p) => p.part)))];
  const sorted = [...rows].sort((a, b) => sortValue(b, sort) - sortValue(a, sort));
  const sortable = (id: string, label: string, flex: number): AppTableColumn => ({
    id,
    label,
    flex,
    named: true,
    numeric: id !== "started",
    sort: { label: t("tokenUse.sortByColumn", { column: label }), direction: sort === id ? "descending" : undefined, onPress: () => onSort(id) },
  });
  const columns: AppTableColumn[] = [
    { id: "name", label: t("tokenUse.session"), flex: 3 },
    sortable("started", t("tokenUse.started"), 2),
    sortable("total", t("tokenUse.total"), 1),
    ...parts.map((p) => sortable(p, partName(t, p), 1)),
  ];
  return (
    <Section title={t("tokenUse.sessions")} help={t("tokenUse.help.sessions")} testID="token-use-sessions">
      {rows.length === 0 ? (
        <Nothing text={t("tokenUse.noSessions")} />
      ) : (
        <>
          {wide ? null : (
            <SelectField
              testID="token-use-sort"
              label={t("tokenUse.sortBy")}
              value={sort}
              onChange={onSort}
              options={columns.slice(1).map((c) => ({ value: c.id, label: c.label }))}
            />
          )}
          <AppTable
            label={t("tokenUse.sessions")}
            columns={columns}
            rows={sorted.map((r) => ({
              key: r.id,
              testID: `token-use-session-${r.id}`,
              cells: [
                <SessionLink key="name" label={r.name ?? t("tokenUse.unnamed", { id: r.id.slice(0, 8) })} href={`/token-use?of=session&id=${encodeURIComponent(r.id)}`} onPress={() => onOpen({ kind: "session", id: r.id })} />,
                <AppText key="started" tabular>{formatDateTime(new Date(r.started))}</AppText>,
                <Figure key="total" value={r.figures.total} />,
                ...parts.map((p) => <Figure key={p} value={partTotal(r, p)} />),
              ],
            }))}
          />
        </>
      )}
    </Section>
  );
}
