// Tasks and sessions (contracts/ui.md *Content* 9): name, started, total and the parts, sortable by a
// button in a column's head (R-CHIP-1) or, where the rows stack, by *Sort by*; a row opens its page.
// A coordinator's sessions add up to its total, so the tasks it handed out stand in a table of their own.
import type { SubjectKind, TokenSubject, UseRow } from "@micold/protocol";
import React, { type Ref } from "react";
import { View } from "react-native";
import { AppTable, AppText, useTableStacked, type AppTableColumn } from "../../../ui";
import { SelectField } from "../../../ui/SelectField";
import { TextLink, type TextLinkProps } from "../../../ui/TextLink";
import { useTranslator } from "../../../i18n/IntlProvider";
import { useLayout } from "../../../theme/layout";
import { spacing } from "../../../theme/tokens.generated";
import { Figure } from "./Figure";
import { Heading, Nothing, Section } from "./Section";
import { partName } from "./format";

const partTotal = (row: UseRow, part: string) => row.parts.filter((p) => p.part === part).reduce((n, p) => n + p.figures.total, 0);

const sortValue = (row: UseRow, sort: string) => (sort === "started" ? row.started : sort === "total" ? row.figures.total : partTotal(row, sort));

/** Stacked, the name is the row's way in and takes its whole width. */
function RowLink(props: TextLinkProps) {
  return <TextLink {...props} row={useTableStacked()} />;
}

export interface UseListProps {
  /** Whose page it is. */
  of: SubjectKind;
  rows: readonly UseRow[];
  /** Rows the view left out. */
  unlisted: number;
  /** `total`, `started` or a part. */
  sort: string;
  onSort(sort: string): void;
  onOpen(subject: TokenSubject): void;
  /** A coordinator's tasks, which the line beside its total leads to. */
  handedOutRef?: Ref<React.ComponentRef<typeof View>>;
}

export function UseList({ of, rows, unlisted, sort, onSort, onOpen, handedOutRef }: UseListProps) {
  const { t } = useTranslator();
  const coordinator = of === "coordinator";
  const title = t(of === "project" ? "tokenUse.tasksAndSessions" : "tokenUse.sessions");
  const help = t(of === "project" ? "tokenUse.help.rows" : coordinator ? "tokenUse.help.coordinatorRows" : "tokenUse.help.sessions");
  const empty = t(of === "project" ? "tokenUse.noRows" : coordinator ? "tokenUse.noOwnSessions" : "tokenUse.noSessions");
  const table = { of, sort, onSort, onOpen };
  return (
    <Section title={title} help={help} testID="token-use-sessions">
      <Rows {...table} label={title} rows={coordinator ? rows.filter((r) => r.kind === "session") : rows} empty={empty} sortID="token-use-sort" />
      {coordinator ? (
        <View ref={handedOutRef} testID="token-use-handed-out" style={{ gap: spacing.md }}>
          <Heading>{t("tokenUse.handedOut")}</Heading>
          <Rows {...table} label={t("tokenUse.handedOut")} rows={rows.filter((r) => r.kind === "task")} empty={t("tokenUse.noHandedOut")} sortID="token-use-sort-tasks" />
        </View>
      ) : null}
      {unlisted > 0 ? (
        <AppText role="caption" tone="muted">
          {t("tokenUse.rowsLeft", { count: unlisted })}
        </AppText>
      ) : null}
    </Section>
  );
}

function Rows({ of, label, rows, empty, sort, onSort, onOpen, sortID }: Pick<UseListProps, "of" | "rows" | "sort" | "onSort" | "onOpen"> & { label: string; empty: string; sortID: string }) {
  const { t, formatDateTime } = useTranslator();
  const { wide } = useLayout();
  if (rows.length === 0) return <Nothing text={empty} />;
  const parts = [...new Set(rows.flatMap((r) => r.parts.map((p) => p.part)))];
  // A coordinator's two tables share the sorting; one without that column goes by total.
  const by = sort === "started" || sort === "total" || parts.includes(sort) ? sort : "total";
  const sorted = [...rows].sort((a, b) => sortValue(b, by) - sortValue(a, by));
  const sortable = (id: string, name: string, flex: number): AppTableColumn => ({
    id,
    label: name,
    flex,
    named: true,
    numeric: id !== "started",
    sort: { label: t("tokenUse.sortByColumn", { column: name }), direction: by === id ? "descending" : undefined, onPress: () => onSort(id) },
  });
  const tasks = rows.every((r) => r.kind === "task");
  const columns: AppTableColumn[] = [
    { id: "name", label: t(of === "project" ? "tokenUse.name" : tasks ? "tokenUse.task" : "tokenUse.session"), flex: 3 },
    sortable("started", t("tokenUse.started"), 2),
    sortable("total", t("tokenUse.total"), 1),
    ...parts.map((p) => sortable(p, partName(t, p), 1)),
  ];
  return (
    <>
      {wide ? null : <SelectField testID={sortID} label={t("tokenUse.sortBy")} value={by} onChange={onSort} options={columns.slice(1).map((c) => ({ value: c.id, label: c.label }))} />}
      <AppTable
        label={label}
        columns={columns}
        rows={sorted.map((r) => ({
          key: `${r.kind}/${r.id}`,
          testID: `token-use-${r.kind}-${r.id}`,
          cells: [
            <View key="name">
              <RowLink
                label={r.name ?? t(r.kind === "task" ? "tokenUse.unnamedTask" : "tokenUse.unnamed", { id: r.id.slice(0, 8) })}
                href={`/token-use?of=${r.kind}&id=${encodeURIComponent(r.id)}`}
                onPress={() => onOpen({ kind: r.kind, id: r.id })}
              />
              {of === "project" && r.kind === "session" ? (
                <AppText role="caption" tone="muted">
                  {t("tokenUse.withoutTask")}
                </AppText>
              ) : null}
            </View>,
            <AppText key="started" tabular>
              {formatDateTime(new Date(r.started))}
            </AppText>,
            <Figure key="total" value={r.figures.total} />,
            ...parts.map((p) => <Figure key={p} value={partTotal(r, p)} />),
          ],
        }))}
      />
    </>
  );
}
