// The daemon's issue label to branch type mapping (#2061 M5d): what names a worktree made from an
// issue (`fix/42_...`). Rows are edited here and saved together; the first label an issue has wins.
import React, { useEffect, useState } from "react";
import { View } from "react-native";
import type { DaemonId, LabelType } from "@micold/protocol";
import { AppButton, AppText, AppTextField } from "../../ui";
import { useApi } from "../../platform/api/ApiProvider";
import { useT } from "../../i18n/IntlProvider";
import type { MessageId } from "../../i18n/catalog";
import { spacing } from "../../theme/tokens.generated";
import { errorKeyOf } from "../../platform/api/errors";
import { useRequest } from "../../platform/api/useRequest";

/** The conventional-commit types a mapping may name (`ConventionalType`). */
export const COMMIT_TYPES: readonly string[] = ["feat", "fix", "chore", "docs", "refactor", "test", "build", "ci", "perf", "style"];

/** The first problem a mapping has before it is sent, as a message key; the daemon checks it again. */
export function mappingProblem(rows: readonly LabelType[]): MessageId | null {
  const seen = new Set<string>();
  for (const r of rows) {
    const key = r.label.trim().toLowerCase();
    if (key === "") return "settings.labels.blank";
    if (seen.has(key)) return "settings.labels.repeated";
    seen.add(key);
    if (!COMMIT_TYPES.includes(r.type.trim())) return "settings.labels.unknownType";
  }
  return null;
}

export function LabelMappingEditor({ daemon }: { daemon: DaemonId }) {
  const t = useT();
  const { orchestrator } = useApi();
  const [rows, setRows] = useState<LabelType[] | undefined>();
  const [loadFailure, setLoadFailure] = useState<MessageId | null>(null);
  const [saved, setSaved] = useState(false);
  const { busy, failure, run, clear } = useRequest();
  useEffect(() => {
    let current = true;
    setRows(undefined);
    setLoadFailure(null);
    orchestrator.getLabelMapping(daemon).then(
      (r) => current && setRows(r),
      (err: unknown) => current && setLoadFailure(errorKeyOf(err)),
    );
    return () => {
      current = false;
    };
  }, [orchestrator, daemon]);
  const edit = (next: LabelType[]) => {
    setRows(next);
    setSaved(false);
    clear();
  };
  const problem = rows ? mappingProblem(rows) : null;
  const save = () =>
    rows &&
    run(
      () => orchestrator.setLabelMapping(daemon, rows.map((r) => ({ label: r.label.trim(), type: r.type.trim() }))),
      (now) => {
        setRows(now);
        setSaved(true);
      },
    );
  return (
    <View style={{ gap: spacing.sm }}>
      <AppText role="bodyStrong">{t("settings.labels.title")}</AppText>
      <AppText role="caption" tone="muted">{t("settings.labels.hint")}</AppText>
      {loadFailure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t("settings.loadFailed", { reason: t(loadFailure) })}
        </AppText>
      ) : null}
      {rows?.map((r, i) => (
        <View key={i} style={{ flexDirection: "row", gap: spacing.sm, alignItems: "center" }}>
          <View style={{ flex: 1 }}>
            <AppTextField label={t("settings.labels.label")} accessibilityLabel={t("settings.labels.labelN", { n: i + 1 })} value={r.label} onChangeText={(label) => edit(rows.map((x, j) => (j === i ? { ...x, label } : x)))} autoCapitalize="none" disabled={busy} />
          </View>
          <View style={{ width: 120 }}>
            <AppTextField label={t("settings.labels.type")} accessibilityLabel={t("settings.labels.typeN", { n: i + 1 })} value={r.type} onChangeText={(type) => edit(rows.map((x, j) => (j === i ? { ...x, type } : x)))} autoCapitalize="none" disabled={busy} />
          </View>
          <AppButton label={t("common.remove")} disabled={busy} onPress={() => edit(rows.filter((_, j) => j !== i))} accessibilityLabel={t("settings.labels.remove", { n: i + 1 })} />
        </View>
      ))}
      {rows ? (
        <View style={{ flexDirection: "row", gap: spacing.sm, alignItems: "center" }}>
          <AppButton label={t("settings.labels.add")} disabled={busy} onPress={() => edit([...rows, { label: "", type: "feat" }])} />
          <AppButton label={t("settings.save")} emphasis="tonal" disabled={busy || problem !== null} onPress={save} accessibilityLabel={t("settings.labels.save")} />
          {saved ? <AppText role="caption" tone="muted">{t("settings.saved")}</AppText> : null}
        </View>
      ) : null}
      {problem ? (
        <AppText role="caption" tone="muted" testID="settings-labels-problem">
          {t(problem)}
        </AppText>
      ) : null}
      {failure ? (
        <AppText role="caption" tone="danger" accessibilityRole="alert">
          {t(failure)}
        </AppText>
      ) : null}
    </View>
  );
}
